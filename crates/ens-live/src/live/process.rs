// Живой процесс игры: только чтение. Дескриптор открывается с правами PROCESS_VM_READ |
// PROCESS_QUERY_INFORMATION и ничем больше — записать через него нельзя, это гарантирует Windows.
// Здесь нет и не должно быть записи в память, внедрения, потоков в чужом процессе и отладочных прав
// (проверяется тестом `no_write_or_injection_calls`).
use std::ffi::c_void;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, FILETIME, HANDLE, HMODULE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Memory::{
    VirtualQueryEx, MEMORY_BASIC_INFORMATION, MEM_COMMIT, MEM_PRIVATE, PAGE_EXECUTE_READWRITE, PAGE_READWRITE,
};
#[cfg(test)]
use windows_sys::Win32::System::Memory::MEM_RESERVE;
use windows_sys::Win32::System::ProcessStatus::{
    K32EnumProcessModulesEx, K32GetModuleFileNameExW, K32GetModuleInformation, K32GetProcessMemoryInfo,
    K32QueryWorkingSetEx, LIST_MODULES_ALL, MODULEINFO, PROCESS_MEMORY_COUNTERS, PSAPI_WORKING_SET_EX_INFORMATION,
};
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, GetProcessId, GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
};

use super::mem::{MemError, MemRead, Region, MAX_READ};
use super::profile::Profile;

/// Единственные права дескриптора: читать память и спрашивать о процессе.
pub const ACCESS: u32 = PROCESS_VM_READ | PROCESS_QUERY_INFORMATION;

/// Конец пользовательского адресного пространства x64.
const USER_END: u64 = 0x7FFF_FFFF_0000;
/// Защита от бесконечного перечисления областей.
const MAX_REGIONS: usize = 1 << 20;
const STILL_ACTIVE: u32 = 259;
const PAGE: u64 = super::ecs::PAGE;
/// Сколько страниц спрашивать за раз.
const WS_BATCH: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachError {
    NotRunning,
    /// Процессов с этим именем несколько — не угадываем.
    SeveralProcesses(usize),
    /// Windows не дала открыть процесс (код ошибки).
    NoAccess(u32),
    /// Не удалось спросить систему (код ошибки).
    System(u32),
}

/// Описание области от VirtualQueryEx.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawRegion {
    pub base: u64,
    pub alloc_base: u64,
    pub size: u64,
    pub state: u32,
    pub protect: u32,
    pub kind: u32,
}

/// Читаем при поиске только обычную выделенную память с чтением и записью. Образы и отображения
/// файлов, страницы-сторожа, некэшируемую и write-combine (память видеокарты) не трогаем.
pub fn is_scannable(r: &RawRegion) -> bool {
    r.state == MEM_COMMIT && r.kind == MEM_PRIVATE && (r.protect == PAGE_READWRITE || r.protect == PAGE_EXECUTE_READWRITE)
}

/// Можно ли читать по указателю: выделенная страница с обычным правом чтения. Сторож, NOACCESS,
/// некэшируемая и write-combine — нельзя: чтение сторожа снимает его и роняет поток игры.
pub fn may_read(r: &RawRegion) -> bool {
    r.state == MEM_COMMIT && readable_protection(r.protect)
}

fn readable_protection(p: u32) -> bool {
    // PAGE_READONLY, READWRITE, WRITECOPY, EXECUTE_READ, EXECUTE_READWRITE, EXECUTE_WRITECOPY —
    // ровно одно из них и никаких модификаторов.
    matches!(p, 0x02 | 0x04 | 0x08 | 0x20 | 0x40 | 0x80)
}

/// Признаки страницы от QueryWorkingSetEx: бит 0 — «в ОЗУ», биты 4…14 — права страницы.
fn in_ram(flags: usize) -> bool {
    flags & 1 != 0
}
fn ws_protect(flags: usize) -> u32 {
    (flags >> 4) as u32 & 0x7FF
}

/// Главный модуль: ровно один модуль с этим именем файла (регистр не важен).
pub fn main_module<'a>(modules: &'a [Module], exe_name: &str) -> Option<&'a Module> {
    let mut it = modules.iter().filter(|m| m.name().eq_ignore_ascii_case(exe_name));
    match (it.next(), it.next()) {
        (Some(m), None) => Some(m),
        _ => None,
    }
}

/// По выделениям (`AllocationBase`): от первого до последнего читаемого куска каждого выделения.
/// `list` идёт по возрастанию адресов.
pub fn group_allocations(list: &[RawRegion]) -> Vec<Region> {
    let mut out: Vec<(u64, Region)> = Vec::new();
    for r in list.iter().filter(|r| is_scannable(r)) {
        let end = r.base.saturating_add(r.size);
        match out.last_mut() {
            Some((a, g)) if *a == r.alloc_base => g.size = end.saturating_sub(g.base),
            _ => out.push((r.alloc_base, Region { base: r.base, size: r.size })),
        }
    }
    out.into_iter().map(|(_, g)| g).collect()
}

/// Читаемые куски внутри окна; соседние склеиваются.
pub fn readable_runs(list: &[RawRegion], window: Region) -> Vec<Region> {
    let mut out: Vec<Region> = Vec::new();
    for r in list.iter().filter(|r| is_scannable(r)) {
        let from = r.base.max(window.base);
        let to = r.base.saturating_add(r.size).min(window.end());
        if to <= from {
            continue;
        }
        match out.last_mut() {
            Some(p) if p.end() == from => p.size = to - p.base,
            _ => out.push(Region { base: from, size: to - from }),
        }
    }
    out
}

fn wide_to_string(w: &[u16]) -> String {
    let n = w.iter().position(|&c| c == 0).unwrap_or(w.len());
    String::from_utf16_lossy(&w[..n])
}

/// Номера процессов с таким именем exe (без учёта регистра). Сами процессы не открываются.
pub fn find_pids(exe_name: &str) -> Result<Vec<u32>, AttachError> {
    // SAFETY: снимок списка процессов; дескриптор закрывается ниже, структура задана по документации.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return Err(AttachError::System(GetLastError()));
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let want = exe_name.to_lowercase();
        let mut out = Vec::new();
        let mut more = Process32FirstW(snap, &mut e);
        if more == 0 {
            let code = GetLastError();
            CloseHandle(snap);
            return Err(AttachError::System(code));
        }
        while more != 0 {
            if wide_to_string(&e.szExeFile).to_lowercase() == want {
                out.push(e.th32ProcessID);
            }
            more = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
        Ok(out)
    }
}

/// Ровно один процесс, иначе отказ.
pub fn single_pid(pids: &[u32]) -> Result<u32, AttachError> {
    match pids {
        [] => Err(AttachError::NotRunning),
        [p] => Ok(*p),
        many => Err(AttachError::SeveralProcesses(many.len())),
    }
}

/// Модуль процесса.
#[derive(Clone, Debug)]
pub struct Module {
    pub path: PathBuf,
    pub base: u64,
    pub size: u64,
}

impl Module {
    pub fn name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }
}

/// Процесс, открытый только на чтение, пока сборка не опознана: можно узнать путь exe и время
/// запуска (их отдаёт ядро), но читать память нельзя — у типа нет MemRead.
pub struct ProcessHandle {
    handle: HANDLE,
}

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        // SAFETY: дескриптор наш и закрывается один раз.
        unsafe { CloseHandle(self.handle) };
    }
}

impl ProcessHandle {
    pub fn open(pid: u32) -> Result<ProcessHandle, AttachError> {
        // SAFETY: обычный вызов; права — только ACCESS, дескриптор не наследуется.
        let handle = unsafe { OpenProcess(ACCESS, 0, pid) };
        if handle.is_null() {
            // SAFETY: сразу после неудачного вызова.
            return Err(AttachError::NoAccess(unsafe { GetLastError() }));
        }
        Ok(ProcessHandle { handle })
    }

    /// Разрешить чтение памяти. Профиль выдаётся только по SHA-256 файла exe известной сборки.
    pub fn into_reader(self, _known_build: &Profile) -> ProcessMem {
        ProcessMem { process: self }
    }

    /// Файл exe процесса. Путь отдаёт ядро — память процесса не читается.
    pub fn exe_path(&self) -> Option<PathBuf> {
        let mut buf = vec![0u16; 32768];
        let mut len = buf.len() as u32;
        // SAFETY: длина буфера передаётся и возвращается в символах.
        let ok = unsafe { QueryFullProcessImageNameW(self.handle, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len) };
        (ok != 0 && len > 0 && (len as usize) < buf.len()).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
    }

    /// Номер процесса (спрашиваем ядро по дескриптору).
    pub fn pid(&self) -> u32 {
        // SAFETY: дескриптор действителен.
        unsafe { GetProcessId(self.handle) }
    }

    pub fn is_alive(&self) -> bool {
        let mut code = 0u32;
        // SAFETY: дескриптор действителен, пишем в локальную переменную.
        let ok = unsafe { GetExitCodeProcess(self.handle, &mut code) };
        ok != 0 && code == STILL_ACTIVE
    }

    /// Когда процесс запущен.
    pub fn started(&self) -> Option<SystemTime> {
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
        // SAFETY: все четыре указателя — на локальные структуры.
        let ok = unsafe { GetProcessTimes(self.handle, &mut created, &mut exited, &mut kernel, &mut user) };
        if ok == 0 {
            return None;
        }
        // FILETIME — сотни наносекунд с 1601 года.
        let t = ((created.dwHighDateTime as u64) << 32) | created.dwLowDateTime as u64;
        let unix_100ns = t.checked_sub(116_444_736_000_000_000)?;
        Some(SystemTime::UNIX_EPOCH + Duration::new(unix_100ns / 10_000_000, (unix_100ns % 10_000_000) as u32 * 100))
    }

    /// Области адресного пространства, пересекающие `[from, to)`.
    fn query(&self, from: u64, to: u64) -> Vec<RawRegion> {
        let mut out = Vec::new();
        let mut at = from;
        while at < to.min(USER_END) && out.len() < MAX_REGIONS {
            let Some(r) = self.query_one(at) else { break };
            let Some(next) = r.base.checked_add(r.size) else { break };
            if next <= at {
                break;
            }
            out.push(r);
            at = next;
        }
        out
    }

    fn query_one(&self, at: u64) -> Option<RawRegion> {
        // SAFETY: нулевая структура допустима; размер передаётся верно.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let n = unsafe {
            VirtualQueryEx(self.handle, at as *const c_void, &mut info, std::mem::size_of::<MEMORY_BASIC_INFORMATION>())
        };
        (n != 0).then(|| RawRegion {
            base: info.BaseAddress as u64,
            alloc_base: info.AllocationBase as u64,
            size: info.RegionSize as u64,
            state: info.State,
            protect: info.Protect,
            kind: info.Type,
        })
    }
}

/// Процесс опознанной сборки: чтение памяти.
pub struct ProcessMem {
    process: ProcessHandle,
}

impl std::ops::Deref for ProcessMem {
    type Target = ProcessHandle;
    fn deref(&self) -> &ProcessHandle {
        &self.process
    }
}

impl ProcessMem {
    /// Рабочий набор (занятая физическая память) процесса в байтах.
    pub fn working_set(&self) -> Option<u64> {
        // SAFETY: нулевая структура допустима, размер передаётся верно.
        let mut c: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        let ok = unsafe { K32GetProcessMemoryInfo(self.handle, &mut c, size) };
        (ok != 0).then(|| c.WorkingSetSize as u64)
    }

    /// Части участка, чьи страницы сейчас лежат в ОЗУ. Только их читает скан: чтение выделенной,
    /// но не занятой страницы заставило бы Windows выдать под неё память, а выгруженной — поднять
    /// её с диска. Вопрос о страницах их не трогает. Не получилось спросить — не читаем.
    fn resident(&self, run: Region) -> Vec<Region> {
        let mut out: Vec<Region> = Vec::new();
        let asked = self.for_each_page(run.base, run.end(), |at, flags| {
            if !in_ram(flags) {
                return;
            }
            let (from, to) = (at.max(run.base), (at + PAGE).min(run.end()));
            match out.last_mut() {
                Some(p) if p.end() == from => p.size = to - p.base,
                _ => out.push(Region { base: from, size: to - from }),
            }
        });
        if !asked {
            out.clear();
        }
        out
    }

    fn all_in_ram_and_readable(&self, from: u64, to: u64) -> bool {
        let mut all = to > from;
        let asked = self.for_each_page(from, to, |_, flags| all &= in_ram(flags) && readable_protection(ws_protect(flags)));
        asked && all
    }

    fn all_readable(&self, from: u64, to: u64) -> bool {
        let mut at = from;
        while at < to {
            let Some(r) = self.query_one(at).filter(|r| may_read(r)) else { return false };
            let next = r.base.saturating_add(r.size);
            if next <= at {
                return false;
            }
            at = next;
        }
        true
    }

    /// Спросить систему о каждой странице участка `[from, to)` (сами страницы не трогаются):
    /// `f(адрес страницы, признаки)`. false — спросить не вышло.
    fn for_each_page(&self, from: u64, to: u64, mut f: impl FnMut(u64, usize)) -> bool {
        let mut page = from / PAGE * PAGE;
        let mut batch = Vec::with_capacity(((to.saturating_sub(page) / PAGE + 1) as usize).min(WS_BATCH));
        while page < to {
            batch.clear();
            while page < to && batch.len() < WS_BATCH {
                // SAFETY: нулевая структура допустима.
                let mut info: PSAPI_WORKING_SET_EX_INFORMATION = unsafe { std::mem::zeroed() };
                info.VirtualAddress = page as *mut c_void;
                batch.push(info);
                page += PAGE;
            }
            let bytes = (batch.len() * std::mem::size_of::<PSAPI_WORKING_SET_EX_INFORMATION>()) as u32;
            // SAFETY: размер буфера передаётся в байтах.
            if unsafe { K32QueryWorkingSetEx(self.handle, batch.as_mut_ptr() as *mut c_void, bytes) } == 0 {
                return false;
            }
            for info in &batch {
                // SAFETY: Flags — всё поле целиком.
                f(info.VirtualAddress as u64, unsafe { info.VirtualAttributes.Flags });
            }
        }
        true
    }

    fn module_path(&self, module: HMODULE) -> Option<PathBuf> {
        let mut buf = vec![0u16; 32768];
        // SAFETY: длина буфера передаётся верно.
        let n = unsafe { K32GetModuleFileNameExW(self.handle, module, buf.as_mut_ptr(), buf.len() as u32) };
        (n > 0 && (n as usize) < buf.len()).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..n as usize])))
    }

    /// Загруженные модули (через чтение их списка в самом процессе, без внедрения).
    /// Пока игра грузит DLL, список может не прочитаться — повторяем несколько раз.
    pub fn modules(&self) -> Result<Vec<Module>, AttachError> {
        let mut last = self.modules_once();
        for _ in 0..3 {
            if last.is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
            last = self.modules_once();
        }
        last
    }

    fn modules_once(&self) -> Result<Vec<Module>, AttachError> {
        let mut list: Vec<HMODULE> = vec![std::ptr::null_mut(); 1024];
        for _ in 0..4 {
            let bytes = (list.len() * std::mem::size_of::<HMODULE>()) as u32;
            let mut needed = 0u32;
            // SAFETY: размер буфера передаётся в байтах.
            let ok = unsafe { K32EnumProcessModulesEx(self.handle, list.as_mut_ptr(), bytes, &mut needed, LIST_MODULES_ALL) };
            if ok == 0 {
                // SAFETY: сразу после неудачного вызова.
                return Err(AttachError::System(unsafe { GetLastError() }));
            }
            let count = needed as usize / std::mem::size_of::<HMODULE>();
            if count <= list.len() {
                list.truncate(count);
                return Ok(list
                    .iter()
                    .filter_map(|&m| {
                        let mut info = MODULEINFO { lpBaseOfDll: std::ptr::null_mut(), SizeOfImage: 0, EntryPoint: std::ptr::null_mut() };
                        // SAFETY: структура и её размер соответствуют.
                        let ok = unsafe { K32GetModuleInformation(self.handle, m, &mut info, std::mem::size_of::<MODULEINFO>() as u32) };
                        (ok != 0).then(|| Module {
                            path: self.module_path(m).unwrap_or_default(),
                            base: info.lpBaseOfDll as u64,
                            size: info.SizeOfImage as u64,
                        })
                    })
                    .collect());
            }
            list.resize(count + 64, std::ptr::null_mut());
        }
        Err(AttachError::System(0))
    }
}

impl MemRead for ProcessMem {
    fn read(&self, addr: u64, buf: &mut [u8]) -> Result<(), MemError> {
        if buf.len() > MAX_READ {
            return Err(MemError::TooLarge(buf.len()));
        }
        let end = addr.checked_add(buf.len() as u64).ok_or(MemError::Unmapped(addr))?;
        if end > USER_END {
            return Err(MemError::Unmapped(addr));
        }
        // Сначала спрашиваем систему о страницах: сторожа и закрытые не трогаем вовсе, даже если
        // на них показал указатель из памяти игры. Обычный случай — все страницы в ОЗУ: это
        // быстрый вопрос по самим страницам. Иначе (сторож в ОЗУ не бывает; нетронутая или
        // выгруженная страница) — медленный VirtualQueryEx.
        if !self.all_in_ram_and_readable(addr, end) && !self.all_readable(addr, end) {
            return Err(MemError::Unmapped(addr));
        }
        let mut got = 0usize;
        // SAFETY: пишем только в свой буфер его длиной; чужой адрес проверяет сама система.
        let ok = unsafe {
            ReadProcessMemory(self.handle, addr as *const c_void, buf.as_mut_ptr() as *mut c_void, buf.len(), &mut got)
        };
        if ok == 0 || got != buf.len() {
            return Err(MemError::Unmapped(addr));
        }
        Ok(())
    }
    fn regions(&self) -> Vec<Region> {
        group_allocations(&self.query(0x10000, USER_END))
    }
    fn readable(&self, r: Region) -> Vec<Region> {
        readable_runs(&self.query(r.base, r.end()), r).into_iter().flat_map(|run| self.resident(run)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::ecs::{self, tests::layout, World, KIND_CLIENT};
    use crate::live::player::{Frame, PositionReader};
    use crate::live::synth::{Synth, WorldSpec, HEAP_SIZE};
    use windows_sys::Win32::System::Memory::{VirtualAlloc, VirtualFree, VirtualProtect, VirtualQuery, MEM_RELEASE};

    /// Память своего (тестового) процесса, освобождается в конце теста.
    struct Alloc(u64);
    impl Alloc {
        fn new(size: u64, kind: u32) -> Alloc {
            let p = unsafe { VirtualAlloc(std::ptr::null(), size as usize, kind, PAGE_READWRITE) };
            assert!(!p.is_null());
            Alloc(p as u64)
        }
        fn commit(&self, off: u64, size: u64) {
            let p = unsafe { VirtualAlloc((self.0 + off) as *const _, size as usize, MEM_COMMIT, PAGE_READWRITE) };
            assert!(!p.is_null());
        }
    }
    impl Drop for Alloc {
        fn drop(&mut self) {
            unsafe { VirtualFree(self.0 as *mut _, 0, MEM_RELEASE) };
        }
    }

    fn me() -> ProcessMem {
        ProcessHandle::open(std::process::id()).unwrap().into_reader(&some_profile())
    }

    fn some_profile() -> crate::live::profile::Profile {
        crate::live::profile::all().remove(0)
    }

    fn protect_of(addr: u64) -> u32 {
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let n = unsafe { VirtualQuery(addr as *const _, &mut info, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) };
        assert!(n > 0);
        info.Protect
    }

    /// Чтение по указателю не должно «съедать» страницу-сторожа (иначе упадёт поток игры).
    #[test]
    fn guard_page_survives_a_pointer_read() {
        let m = me();
        let a = Alloc::new(0x3000, MEM_COMMIT | MEM_RESERVE);
        let mut old = 0;
        assert_ne!(unsafe { VirtualProtect((a.0 + 0x1000) as *const _, 0x1000, PAGE_READWRITE | 0x100, &mut old) }, 0);
        assert!(m.read_u64(a.0 + 0x1000).is_err());
        assert!(m.read_u64(a.0 + 0xFFC).is_err(), "чтение, задевающее сторожа");
        assert!(m.read_vec(a.0, 0x3000).is_err());
        assert_eq!(protect_of(a.0 + 0x1000), PAGE_READWRITE | 0x100, "сторож снят чтением");
        assert!(m.read_u64(a.0).is_ok() && m.read_u64(a.0 + 0x2000).is_ok());
    }

    #[test]
    fn pointer_reads_allow_only_plain_readable_pages() {
        let ok = raw(0x10000, 0x10000, 0x1000);
        for p in [0x02, 0x04, 0x08, 0x20, 0x40, 0x80] {
            assert!(may_read(&RawRegion { protect: p, ..ok }), "{p:#x}");
        }
        assert!(may_read(&RawRegion { kind: 0x100_0000, protect: 0x20, ..ok }), "образ: .text и заголовки");
        for p in [0, 0x01, 0x10, 0x104, 0x204, 0x404, 0x102] {
            assert!(!may_read(&RawRegion { protect: p, ..ok }), "{p:#x}");
        }
        assert!(!may_read(&RawRegion { state: MEM_RESERVE, ..ok }));
    }

    #[test]
    fn main_module_by_name_exactly_one() {
        let m = |p: &str| Module { path: p.into(), base: 1, size: 2 };
        let list = [m(r"C:\g\ENSHROUDED.EXE"), m(r"C:\Windows\ntdll.dll")];
        assert_eq!(main_module(&list, "enshrouded.exe").unwrap().path, list[0].path);
        assert!(main_module(&list[1..], "enshrouded.exe").is_none());
        assert!(main_module(&[m(r"C:\a\enshrouded.exe"), m(r"C:\b\enshrouded.exe")], "enshrouded.exe").is_none());
    }

    #[test]
    fn memory_use_of_self_is_known() {
        assert!(me().working_set().unwrap() > 1 << 20);
    }

    fn raw(base: u64, alloc_base: u64, size: u64) -> RawRegion {
        RawRegion { base, alloc_base, size, state: MEM_COMMIT, protect: PAGE_READWRITE, kind: MEM_PRIVATE }
    }

    #[test]
    fn access_is_read_and_query_only() {
        assert_eq!(ACCESS, 0x0010 | 0x0400);
    }

    #[test]
    fn only_private_read_write_memory_is_scanned() {
        let ok = raw(0x10000, 0x10000, 0x1000);
        assert!(is_scannable(&ok));
        assert!(is_scannable(&RawRegion { protect: PAGE_EXECUTE_READWRITE, ..ok }));
        // NOACCESS, READONLY, EXECUTE_READ, GUARD, NOCACHE, WRITECOMBINE, 0.
        for p in [0x01, 0x02, 0x20, PAGE_READWRITE | 0x100, PAGE_READWRITE | 0x200, PAGE_READWRITE | 0x400, 0] {
            assert!(!is_scannable(&RawRegion { protect: p, ..ok }), "protect {p:#x}");
        }
        assert!(!is_scannable(&RawRegion { state: MEM_RESERVE, ..ok }));
        assert!(!is_scannable(&RawRegion { kind: 0x100_0000, ..ok })); // MEM_IMAGE
        assert!(!is_scannable(&RawRegion { kind: 0x4_0000, ..ok })); // MEM_MAPPED
    }

    #[test]
    fn allocations_are_grouped_and_holes_skipped() {
        let a = 0x10_0000;
        let list = [
            raw(a, a, 0x1000),
            RawRegion { state: MEM_RESERVE, ..raw(a + 0x1000, a, 0x2000) },
            raw(a + 0x3000, a, 0x1000),
            raw(a + 0x4000, a, 0x1000), // соседний кусок того же выделения склеивается
            RawRegion { protect: 0x01, ..raw(a + 0x5000, a, 0x1000) },
            raw(a + 0x6000, a + 0x6000, 0x1000), // другое выделение — своя группа
            RawRegion { protect: 0x01, ..raw(a + 0x7000, a + 0x7000, 0x1000) }, // читать нечего
        ];
        assert_eq!(
            group_allocations(&list),
            vec![Region { base: a, size: 0x5000 }, Region { base: a + 0x6000, size: 0x1000 }]
        );
        assert_eq!(
            readable_runs(&list, Region { base: a + 0x800, size: 0x6800 }),
            vec![
                Region { base: a + 0x800, size: 0x800 },
                Region { base: a + 0x3000, size: 0x2000 },
                Region { base: a + 0x6000, size: 0x1000 },
            ]
        );
    }

    #[test]
    fn reads_own_memory_and_refuses_unmapped() {
        let m = me();
        let value: u64 = 0x1122_3344_5566_7788;
        assert_eq!(m.read_u64(std::hint::black_box(&value) as *const u64 as u64).unwrap(), value);
        assert!(m.read_u64(0x10).is_err());
        assert!(m.read_u64(u64::MAX - 3).is_err());
        assert!(m.is_alive());
        // Резерв без выделения и страница-сторож не читаются и не входят в readable.
        let a = Alloc::new(0x4000, MEM_RESERVE);
        a.commit(0, 0x1000);
        a.commit(0x2000, 0x1000);
        let mut old = 0;
        assert_ne!(unsafe { VirtualProtect((a.0 + 0x2000) as *const _, 0x1000, PAGE_READWRITE | 0x100, &mut old) }, 0);
        // Страницу надо занять: выделенные, но нетронутые, скан не читает.
        unsafe { std::ptr::write_volatile(a.0 as *mut u8, 1) };
        let whole = Region { base: a.0, size: 0x4000 };
        assert_eq!(m.readable(whole), vec![Region { base: a.0, size: 0x1000 }]);
        assert!(m.read_u64(a.0 + 0x1000).is_err());
        assert!(m.read_u64(a.0 + 0xFFC).is_err(), "частичное чтение — ошибка");
        assert!(m.regions().contains(&Region { base: a.0, size: 0x1000 }));
    }

    /// Скан читает только страницы, уже лежащие в ОЗУ: чтение выделенной, но не занятой памяти
    /// заставило бы Windows выдать под неё настоящую (первый живой прогон: +3,2 ГБ у игры).
    #[test]
    fn scan_skips_pages_not_in_ram() {
        let m = me();
        let pages = 1500u64; // больше одной порции запроса
        let a = Alloc::new(pages * 0x1000, MEM_COMMIT | MEM_RESERVE);
        let touched = [3u64, 4, 10, 1100, 1499];
        for p in touched {
            unsafe { std::ptr::write_volatile((a.0 + p * 0x1000) as *mut u8, 1) };
        }
        let whole = Region { base: a.0, size: pages * 0x1000 };
        let run = |p: u64, n: u64| Region { base: a.0 + p * 0x1000, size: n * 0x1000 };
        let want = vec![run(3, 2), run(10, 1), run(1100, 1), run(1499, 1)];
        assert_eq!(m.readable(whole), want);
        // Сам вопрос о страницах их не занимает.
        assert_eq!(m.readable(whole), want);
        // Окно не по границам страниц обрезается по окну.
        let cut = Region { base: a.0 + 3 * 0x1000 + 8, size: 0x1000 };
        assert_eq!(m.readable(cut), vec![cut]);
    }

    /// Проверка перед чтением не должна зависеть от размера области (в игре — гигабайтные куски кучи:
    /// запрос VirtualQueryEx на каждое чтение растянул живой скан до 35 с).
    #[test]
    fn many_reads_in_a_big_region_are_fast() {
        let m = me();
        let pages = 1u64 << 16; // 256 МБ одним куском
        let a = Alloc::new(pages * 0x1000, MEM_COMMIT | MEM_RESERVE);
        for p in 0..pages {
            unsafe { std::ptr::write_volatile((a.0 + p * 0x1000) as *mut u8, 1) };
        }
        let t = std::time::Instant::now();
        for i in 0..1000 {
            assert_eq!(m.read_u8(a.0 + i * 0x1000).unwrap(), 1);
        }
        assert!(t.elapsed() < std::time::Duration::from_millis(500), "{:?}", t.elapsed());
    }

    #[test]
    fn process_facts_about_self() {
        let exe = std::env::current_exe().unwrap();
        let name = exe.file_name().unwrap().to_string_lossy().into_owned();
        assert!(find_pids(&name).unwrap().contains(&std::process::id()));
        assert!(find_pids(&name.to_uppercase()).unwrap().contains(&std::process::id()));
        assert!(find_pids("no-such-process-here.exe").unwrap().is_empty());
        let h = ProcessHandle::open(std::process::id()).unwrap();
        assert_eq!(h.exe_path().unwrap().file_name(), exe.file_name());
        let age = std::time::SystemTime::now().duration_since(h.started().unwrap()).unwrap();
        assert!(age.as_secs() < 3600);
        let m = me();
        let mods = m.modules().unwrap();
        let main = mods.iter().find(|x| x.name().eq_ignore_ascii_case(&name)).expect("нет главного модуля");
        assert_eq!(m.read_vec(main.base, 2).unwrap(), b"MZ");
        assert!(mods.iter().any(|x| x.name().eq_ignore_ascii_case("ntdll.dll")));
    }

    /// Репетиция подключения пробы на настоящем процессе: заголовок и `.text` в памяти против файла.
    #[test]
    fn own_headers_and_text_match_the_file() {
        use crate::live::{pe::PeFile, probe};
        let exe = std::env::current_exe().unwrap();
        let pe = PeFile::parse(std::fs::read(&exe).unwrap()).unwrap();
        let m = me();
        let name = exe.file_name().unwrap().to_string_lossy().into_owned();
        let modules = m.modules().unwrap();
        let main = main_module(&modules, &name).expect("главный модуль по имени exe");
        probe::check_headers(&m, main.base, pe.time_date_stamp, pe.size_of_image).unwrap();
        assert_eq!(main.size, pe.size_of_image as u64);
        let c = probe::compare_text(&m, main.base, &pe).unwrap();
        assert_eq!((c.unreadable, c.diff_bytes), (0, 0), "{:?}", c.ranges);
        assert_eq!(c.foreign_patches(), Some(false));
    }

    #[test]
    fn single_game_process_or_refusal() {
        assert_eq!(single_pid(&[]), Err(AttachError::NotRunning));
        assert_eq!(single_pid(&[7]), Ok(7));
        assert_eq!(single_pid(&[7, 9]), Err(AttachError::SeveralProcesses(2)));
    }

    /// Вся цепочка через настоящий ReadProcessMemory: синтетический мир в памяти тестового процесса.
    #[test]
    fn finds_synthetic_world_in_a_real_process() {
        let lay = layout();
        let ws = lay.world_size;
        let heap = Alloc::new(HEAP_SIZE, MEM_COMMIT | MEM_RESERVE);
        let world = Alloc::new(ws, MEM_COMMIT | MEM_RESERVE);
        let mut s = Synth::new_at(lay, heap.0);
        let spec = WorldSpec { kind: KIND_CLIENT, entities: vec![(3, [3664.0, 100.0, 3556.0], true)], local_player: Some(3) };
        let b = s.world(world.0, ws, 0, &spec);
        for (addr, bytes) in s.mem.blobs() {
            let inside = |a: &Alloc, size: u64| addr >= a.0 && addr + bytes.len() as u64 <= a.0 + size;
            assert!(inside(&heap, HEAP_SIZE) || inside(&world, ws), "кусок вне своих выделений");
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), addr as *mut u8, bytes.len()) };
        }
        let m = me();
        let found = ecs::scan_worlds(&m, &s.lay, ecs::SCAN_CHUNK).unwrap();
        assert_eq!(found, vec![World { base: b.w, kind: KIND_CLIENT }]);
        let mut r = PositionReader::new(b.w);
        match r.tick(&m, &s.lay) {
            Frame::Accepted(p) => assert!((p.x - 3664.0).abs() < 1e-6 && (p.z - 3556.0).abs() < 1e-6),
            other => panic!("{other:?}"),
        }
    }

    /// Защита: в коде «живого» режима и пробы нет ни записи в чужой процесс, ни внедрения, ни отладки.
    #[test]
    fn no_write_or_injection_calls() {
        let banned = [
            concat!("Write", "ProcessMemory"),
            concat!("VirtualProtect", "Ex"),
            concat!("VirtualAlloc", "Ex"),
            concat!("CreateRemote", "Thread"),
            concat!("PROCESS_VM_", "WRITE"),
            concat!("PROCESS_VM_", "OPERATION"),
            concat!("PROCESS_ALL_", "ACCESS"),
            concat!("PROCESS_SUSPEND_", "RESUME"),
            concat!("SeDebug", "Privilege"),
            concat!("AdjustToken", "Privileges"),
            concat!("DebugActive", "Process"),
            concat!("SetWindowsHook", "Ex"),
            concat!("NtWrite", "VirtualMemory"),
            concat!("Open", "Thread"),
            concat!("Suspend", "Thread"),
            concat!("NtSuspend", "Process"),
            concat!("QueueUser", "APC"),
            concat!("SetThread", "Context"),
            concat!("Duplicate", "Handle"),
            concat!("DebugBreak", "Process"),
            concat!("MiniDump", "WriteDump"),
            concat!("PROCESS_CREATE_", "THREAD"),
            concat!("PROCESS_DUP_", "HANDLE"),
            concat!("PROCESS_SET_", "INFORMATION"),
            // Путь exe берём у ядра, а не из памяти процесса.
            concat!("self.module_path(std::ptr::", "null"),
        ];
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files: Vec<_> = std::fs::read_dir(root.join("src/live")).unwrap().map(|e| e.unwrap().path()).collect();
        files.push(root.join("examples/live_probe.rs"));
        files.push(root.join("../../src-tauri/src/live_commands.rs"));
        let mut opens = 0;
        for f in files {
            let text = std::fs::read_to_string(&f).unwrap();
            for b in banned {
                assert!(!text.contains(b), "{}: {b}", f.display());
            }
            opens += text.matches(concat!("OpenProcess", "(")).count();
        }
        assert_eq!(opens, 1, "процесс открывается ровно в одном месте");
        let own = std::fs::read_to_string(root.join("src/live/process.rs")).unwrap();
        assert!(own.contains(concat!("OpenProcess", "(ACCESS, 0, pid)")), "права при открытии — только ACCESS");
    }
}
