// Дескриптор ЗАПИСИ в память игры: права PROCESS_VM_WRITE | PROCESS_VM_OPERATION (+ узнать время
// запуска, чтобы не перепутать процесс). Открывается только после всех проверок защиты и закрывается
// при выключении записи (Drop). Отдельно от дескриптора чтения (`live::process`). Только Windows и
// только с признаком `trainer-write`. Без внедрения, потоков в игре, смены защиты страниц и отладки.
use std::ffi::c_void;
use std::time::SystemTime;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, FILETIME, HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory;
use windows_sys::Win32::System::Memory::{VirtualQueryEx, MEMORY_BASIC_INFORMATION, MEM_COMMIT, MEM_PRIVATE, PAGE_READWRITE};
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_OPERATION, PROCESS_VM_WRITE,
};

use super::hold::MemWrite;
use crate::live::mem::MemError;

pub const WRITE_ACCESS: u32 = PROCESS_VM_WRITE | PROCESS_VM_OPERATION | PROCESS_QUERY_INFORMATION;
/// Конец пользовательского адресного пространства x64.
const USER_END: u64 = 0x7FFF_FFFF_0000;
/// Больше за раз не пишем: «держать значение» пишет 4 байта.
const MAX_WRITE: usize = 8;
/// Телепорт: позиция (три int64) пишется одним вызовом, чтобы игра не увидела смесь старых и новых осей.
pub const MAX_BLOCK: usize = 24;

pub struct ProcessWriter {
    handle: HANDLE,
}

// SAFETY: дескриптор процесса можно использовать из любого потока; живёт в одном потоке службы.
unsafe impl Send for ProcessWriter {}

impl Drop for ProcessWriter {
    fn drop(&mut self) {
        // SAFETY: дескриптор наш и закрывается один раз.
        unsafe { CloseHandle(self.handle) };
    }
}

fn filetime(t: FILETIME) -> u64 {
    ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64
}

fn created(handle: HANDLE) -> Option<SystemTime> {
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut c, mut e, mut k, mut u) = (zero, zero, zero, zero);
    // SAFETY: все четыре указателя — на локальные структуры.
    if unsafe { GetProcessTimes(handle, &mut c, &mut e, &mut k, &mut u) } == 0 {
        return None;
    }
    // FILETIME — сотни наносекунд с 1601 года (та же формула, что у `ProcessHandle::started`).
    let unix_100ns = filetime(c).checked_sub(116_444_736_000_000_000)?;
    Some(SystemTime::UNIX_EPOCH + std::time::Duration::new(unix_100ns / 10_000_000, (unix_100ns % 10_000_000) as u32 * 100))
}

impl ProcessWriter {
    /// Открыть процесс `pid` на запись. `started` — время запуска, которое видел читатель:
    /// не совпало (pid переиспользован другим процессом) — отказ.
    pub fn open(pid: u32, started: SystemTime) -> Result<ProcessWriter, u32> {
        // SAFETY: обычный вызов; дескриптор не наследуется.
        let handle = unsafe { OpenProcess(WRITE_ACCESS, 0, pid) };
        if handle.is_null() {
            // SAFETY: сразу после неудачного вызова.
            return Err(unsafe { GetLastError() });
        }
        let w = ProcessWriter { handle };
        if created(handle) != Some(started) {
            return Err(0);
        }
        Ok(w)
    }
}

impl MemWrite for ProcessWriter {
    fn write(&self, addr: u64, bytes: &[u8]) -> Result<(), MemError> {
        if bytes.is_empty() || bytes.len() > MAX_WRITE {
            return Err(MemError::TooLarge(bytes.len()));
        }
        self.write_checked(addr, bytes)
    }

    /// Блок одним вызовом: телепорт — позиция (24 байта) или скорость (12); время суток — блок синхронизации
    /// часов (24). Те же проверки страницы, что у `write`; другие длины — отказ (лимит `write` в 8 байт так не обойти).
    fn write_block(&self, addr: u64, bytes: &[u8]) -> Result<(), MemError> {
        if !matches!(bytes.len(), 12 | MAX_BLOCK) {
            return Err(MemError::TooLarge(bytes.len()));
        }
        self.write_checked(addr, bytes)
    }
}

impl ProcessWriter {
    fn write_checked(&self, addr: u64, bytes: &[u8]) -> Result<(), MemError> {
        let end = addr.checked_add(bytes.len() as u64).ok_or(MemError::Unmapped(addr))?;
        if addr < 0x10000 || end > USER_END {
            return Err(MemError::Unmapped(addr));
        }
        // Писать только в обычную память данных: выделенная, частная (куча, не образ exe/DLL),
        // ровно PAGE_READWRITE. Код и страницы только для чтения не трогаем — иначе Windows
        // сама сняла бы защиту и «патч кода» случился бы по ошибочному адресу.
        // SAFETY: нулевая структура допустима, размер передаётся верно.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let n = unsafe { VirtualQueryEx(self.handle, addr as *const c_void, &mut info, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) };
        let region_end = (info.BaseAddress as u64).saturating_add(info.RegionSize as u64);
        if n == 0 || info.State != MEM_COMMIT || info.Type != MEM_PRIVATE || info.Protect != PAGE_READWRITE || end > region_end {
            return Err(MemError::Unmapped(addr));
        }
        let mut done = 0usize;
        // SAFETY: читаем только свой буфер его длиной; чужой адрес проверяет сама система
        // (страница должна быть доступна на запись — защиту страниц мы не меняем).
        let ok = unsafe { WriteProcessMemory(self.handle, addr as *const c_void, bytes.as_ptr() as *const c_void, bytes.len(), &mut done) };
        if ok == 0 || done != bytes.len() {
            return Err(MemError::Unmapped(addr));
        }
        Ok(())
    }
}
