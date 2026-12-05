//! План «нового патча»: какие шаги, в каком порядке, с какими аргументами и переменными окружения.
//!
//! План — чистая функция от раскладки папок и настроек: его легко проверить тестами и напечатать
//! (`ens patch --dry-run`). Исполняет план консольная `ens`: каждый шаг — отдельный процесс
//! (сама `ens` с подкомандой или `node` со сборщиком из `scripts/`), так что шаги видны
//! по отдельности и падение одного не оставляет полусобранного состояния у других.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Папки, между которыми работает конвейер.
#[derive(Clone, Debug)]
pub struct Layout {
    /// Папка игры (enshrouded.exe, enshrouded.kfc). Только чтение.
    pub game: PathBuf,
    /// Папка проекта `editor/` (scripts/, src/, crates/, src-tauri/).
    pub editor: PathBuf,
    /// Рабочая папка этой сборки: dump/, assets/, loca/, map/, diff.*.
    pub work: PathBuf,
    /// Номер сборки Steam (buildid).
    pub build: u32,
    /// Прошлая выгрузка для отчёта отличий (папка `<Тип>/<файл>.json`).
    pub prev_dump: Option<PathBuf>,
    /// Строки прошлой сборки (`<Язык>.json`) — для строк локализации в отчёте отличий.
    pub prev_loca: Option<PathBuf>,
    /// Сама `ens` (для шагов-подкоманд и для картинок сборщиков).
    pub ens: PathBuf,
    /// `node` (для сборщиков `scripts/`).
    pub node: PathBuf,
}

impl Layout {
    pub fn dump(&self) -> PathBuf {
        self.work.join("dump")
    }
    pub fn assets(&self) -> PathBuf {
        self.work.join("assets")
    }
    pub fn loca(&self) -> PathBuf {
        self.work.join("loca")
    }
    pub fn map(&self) -> PathBuf {
        self.work.join("map")
    }
    pub fn profiles(&self) -> PathBuf {
        self.editor.join("crates").join("ens-live").join("profiles")
    }
}

/// Настройки прогона.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Пересобрать выгрузку, ассеты и слои карты, даже если они уже есть для этой сборки.
    pub force: bool,
    /// Не собирать плитки карты (самый долгий шаг).
    pub skip_tiles: bool,
    /// Число потоков для шагов `ens`.
    pub threads: Option<usize>,
}

/// Вид шага: от него зависит, чем запускать и можно ли пропустить.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Подкоманда `ens`, результат — папка; пропускается, если папка уже собрана для этой сборки.
    Cached,
    /// Подкоманда `ens`, выполняется всегда.
    Ens,
    /// Сборщик `scripts/*.ts` через `node` + tsx.
    Script,
}

/// Один шаг плана.
#[derive(Clone, Debug)]
pub struct Step {
    pub id: &'static str,
    pub title: &'static str,
    pub kind: Kind,
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub env: Vec<(&'static str, OsString)>,
    pub cwd: PathBuf,
    /// Для `Kind::Cached`: папка результата; в ней пишется метка `.ens-build` с номером сборки.
    pub output: Option<PathBuf>,
}

/// Имя файла-метки «папка собрана полностью для сборки N».
pub const DONE_MARK: &str = ".ens-build";

/// Собрана ли папка для этой сборки (метка пишется только после успешного шага).
pub fn is_done(dir: &Path, build: u32) -> bool {
    std::fs::read_to_string(dir.join(DONE_MARK)).is_ok_and(|s| s.trim() == build.to_string())
}

pub fn mark_done(dir: &Path, build: u32) -> std::io::Result<()> {
    std::fs::write(dir.join(DONE_MARK), format!("{build}\n"))
}

fn os(s: impl Into<OsString>) -> OsString {
    s.into()
}

/// Переменные окружения сборщиков (`scripts/lib/paths.ts`).
pub fn script_env(l: &Layout) -> Vec<(&'static str, OsString)> {
    vec![
        ("ENS_DUMP", l.dump().into()),
        ("ENS_LOCA", l.loca().into()),
        ("ENS_ASSETS", l.assets().into()),
        ("ENS_MAP", l.map().into()),
        ("ENS_BUILD", l.build.to_string().into()),
        ("ENS_GAME", l.game.clone().into()),
        ("ENS_EXE", l.ens.clone().into()),
    ]
}

/// Шаги по порядку. Сборщики идут после выгрузки и ассетов; иконки и ассеты интерфейса —
/// после данных (берут из них список предметов и узлов дерева); карта — после слоёв.
pub fn plan(l: &Layout, o: &Options) -> Vec<Step> {
    let threads: Vec<OsString> = o.threads.map(|t| vec![os("--threads"), os(t.to_string())]).unwrap_or_default();
    let ens = |id, title, kind, mut args: Vec<OsString>, output: Option<PathBuf>, with_threads: bool| {
        if with_threads {
            args.extend(threads.iter().cloned());
        }
        Step { id, title, kind, program: l.ens.clone(), args, env: Vec::new(), cwd: l.editor.clone(), output }
    };
    let game = || os(&l.game);
    let tsx = l.editor.join("node_modules").join("tsx").join("dist").join("cli.mjs");
    let script = |id, title, file: &str| Step {
        id,
        title,
        kind: Kind::Script,
        program: l.node.clone(),
        args: vec![tsx.clone().into(), os(format!("scripts/{file}"))],
        env: script_env(l),
        cwd: l.editor.clone(),
        output: None,
    };

    let mut steps = vec![
        ens("dump", "выгрузка ресурсов", Kind::Cached, vec![os("dump"), game(), os("-o"), l.dump().into()], Some(l.dump()), true),
        ens(
            "assets-ui",
            "текстуры интерфейса",
            Kind::Cached,
            vec![os("assets"), os("ui"), game(), os("-o"), l.assets().into()],
            Some(l.assets().join("ui")),
            true,
        ),
        ens(
            "assets-fonts",
            "шрифты",
            Kind::Cached,
            vec![os("assets"), os("fonts"), game(), os("-o"), l.assets().into()],
            Some(l.assets().join("fonts")),
            false,
        ),
        ens("loca", "строки (все языки)", Kind::Cached, vec![os("assets"), os("loca"), game(), os("-o"), l.loca().into()], Some(l.loca()), false),
        ens("map-layers", "слои карты", Kind::Cached, vec![os("map-layers"), game(), os("-o"), l.map().into()], Some(l.map()), false),
        script("data", "данные редактора (src/data)", "build-data.ts"),
        script("assets", "ассеты интерфейса (src/assets)", "build-assets.ts"),
        script("icons", "иконки предметов", "build-item-icons.ts"),
        script("map", "карта: данные, фон, значки", "build-map.ts"),
    ];
    if !o.skip_tiles {
        steps.push(script("map-tiles", "карта: плитки приближения", "build-map-tiles.ts"));
    }
    steps.push(ens(
        "profile",
        "профиль трейнера и таблица стопок",
        Kind::Ens,
        vec![os("profile"), game(), os("--dump"), l.dump().into(), os("-o"), l.profiles().into()],
        None,
        false,
    ));
    if let Some(prev) = &l.prev_dump {
        let mut args = vec![os("diff"), prev.into(), l.dump().into(), os("-o"), l.work.clone().into()];
        if let Some(loca) = &l.prev_loca {
            args.extend([os("--loca-old"), loca.into(), os("--loca-new"), l.loca().into()]);
        }
        steps.push(ens("diff", "отличия от прошлой сборки", Kind::Ens, args, None, true));
    }
    steps
}

/// Номер сборки из имени папки выгрузки: `…build27054636` или `ens-build27054636`.
pub fn build_of_dir(name: &str) -> Option<u32> {
    let at = name.rfind("build")? + "build".len();
    let digits: String = name[at..].chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// Прошлая выгрузка: самая новая сборка меньше `build` среди `выгрузка-полная-build*`
/// и `ens-build*/dump` в папке данных. Папки без номера и неполные (без `ItemInfo/`) не берутся.
pub fn find_prev_dump(data_dir: &Path, build: u32) -> Option<PathBuf> {
    let mut best: Option<(u32, PathBuf)> = None;
    for entry in std::fs::read_dir(data_dir).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let dir = if name.starts_with("выгрузка-полная-build") {
            entry.path()
        } else if name.starts_with("ens-build") {
            entry.path().join("dump")
        } else {
            continue;
        };
        let Some(b) = build_of_dir(&name) else { continue };
        if b >= build || !dir.join("ItemInfo").is_dir() {
            continue;
        }
        if best.as_ref().is_none_or(|(bb, _)| b > *bb) {
            best = Some((b, dir));
        }
    }
    best.map(|(_, d)| d)
}

/// Строки прошлой сборки рядом с её выгрузкой: `ens-buildN/loca` или `локализация-buildN`.
pub fn find_prev_loca(prev_dump: &Path) -> Option<PathBuf> {
    let parent = prev_dump.parent()?;
    let name = prev_dump.file_name()?.to_string_lossy().into_owned();
    let candidate = if name == "dump" {
        parent.join("loca")
    } else {
        parent.join(format!("локализация-build{}", build_of_dir(&name)?))
    };
    candidate.join("En_Us.json").is_file().then_some(candidate)
}

/// Итог одного шага для отчёта.
#[derive(Clone, Debug)]
pub enum Outcome {
    Done(Duration),
    Skipped,
    Failed(String),
}

/// Отчёт `patch-report.md`.
pub fn report(l: &Layout, results: &[(Step, Outcome)]) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "# Новый патч: сборка {}\n", l.build);
    let _ = writeln!(s, "- Игра: `{}`", l.game.display());
    let _ = writeln!(s, "- Рабочая папка: `{}`", l.work.display());
    match &l.prev_dump {
        Some(p) => {
            let _ = writeln!(s, "- Прошлая выгрузка: `{}` (отличия — `diff.md`)", p.display());
        }
        None => {
            let _ = writeln!(s, "- Прошлая выгрузка не найдена — отчёта отличий нет");
        }
    }
    let _ = writeln!(s, "\n| Шаг | Что | Итог |\n|---|---|---|");
    for (step, outcome) in results {
        let res = match outcome {
            Outcome::Done(d) => format!("готово, {:.1} с", d.as_secs_f64()),
            Outcome::Skipped => "уже собрано для этой сборки".to_string(),
            Outcome::Failed(e) => format!("**ошибка:** {}", e.replace('|', "\\|").replace('\n', " ")),
        };
        let _ = writeln!(s, "| `{}` | {} | {} |", step.id, step.title, res);
    }
    let _ = writeln!(
        s,
        "\nДальше: `git diff --stat` в `editor/` — что поменялось в данных программы; `diff.md` — что поменялось в игре."
    );
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(prev: bool) -> Layout {
        Layout {
            game: "G".into(),
            editor: "E".into(),
            work: "W".into(),
            build: 27063612,
            prev_dump: prev.then(|| PathBuf::from("P")),
            prev_loca: prev.then(|| PathBuf::from("PL")),
            ens: "ens".into(),
            node: "node".into(),
        }
    }

    fn ids(steps: &[Step]) -> Vec<&str> {
        steps.iter().map(|s| s.id).collect()
    }

    #[test]
    fn full_plan_order() {
        let steps = plan(&layout(true), &Options::default());
        assert_eq!(
            ids(&steps),
            [
                "dump", "assets-ui", "assets-fonts", "loca", "map-layers", "data", "assets", "icons", "map", "map-tiles",
                "profile", "diff"
            ]
        );
    }

    #[test]
    fn options_drop_steps_and_pass_threads() {
        let o = Options { skip_tiles: true, threads: Some(3), ..Options::default() };
        let steps = plan(&layout(false), &o);
        assert!(!ids(&steps).contains(&"map-tiles") && !ids(&steps).contains(&"diff"));
        let dump = &steps[0];
        assert_eq!(dump.args.last().unwrap(), "3");
        assert_eq!(dump.output.as_deref(), Some(Path::new("W").join("dump").as_path()));
    }

    #[test]
    fn scripts_get_env_and_tsx() {
        let steps = plan(&layout(true), &Options::default());
        let data = steps.iter().find(|s| s.id == "data").unwrap();
        assert_eq!(data.kind, Kind::Script);
        assert_eq!(data.program, PathBuf::from("node"));
        assert_eq!(data.args[1], "scripts/build-data.ts");
        let env: std::collections::HashMap<_, _> = data.env.iter().cloned().collect();
        assert_eq!(env["ENS_BUILD"], "27063612");
        assert_eq!(env["ENS_DUMP"], Path::new("W").join("dump").as_os_str());
        assert_eq!(env["ENS_EXE"], "ens");
        assert_eq!(env["ENS_GAME"], layout(true).game.as_os_str());
        let diff = steps.iter().find(|s| s.id == "diff").unwrap();
        assert!(diff.args.iter().any(|a| a == "--loca-old") && diff.args.last().unwrap() == Path::new("W").join("loca").as_os_str());
    }

    #[test]
    fn build_number_from_dir_name() {
        assert_eq!(build_of_dir("выгрузка-полная-build27054636"), Some(27054636));
        assert_eq!(build_of_dir("ens-build27063612"), Some(27063612));
        assert_eq!(build_of_dir("выгрузка-27063612.log"), None);
        assert_eq!(build_of_dir("ассеты-build"), None);
    }

    #[test]
    fn prev_dump_is_newest_older_complete() {
        let root = std::env::temp_dir().join(format!("ens-patch-prev-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in [
            "выгрузка-полная-build26430625/ItemInfo",
            "выгрузка-полная-build27054636/ItemInfo",
            "выгрузка-полная-build27063612/ItemInfo",
            "ens-build27060000/dump",
            "выгрузка-build27059999",
        ] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        // ens-build27060000/dump без ItemInfo — неполная, не берётся
        assert_eq!(find_prev_dump(&root, 27063612), Some(root.join("выгрузка-полная-build27054636")));
        std::fs::create_dir_all(root.join("ens-build27060000/dump/ItemInfo")).unwrap();
        assert_eq!(find_prev_dump(&root, 27063612), Some(root.join("ens-build27060000").join("dump")));
        assert_eq!(find_prev_dump(&root, 26430625), None);
        assert_eq!(find_prev_loca(&root.join("ens-build27060000").join("dump")), None);
        std::fs::create_dir_all(root.join("локализация-build27054636")).unwrap();
        std::fs::write(root.join("локализация-build27054636/En_Us.json"), "{}").unwrap();
        assert_eq!(
            find_prev_loca(&root.join("выгрузка-полная-build27054636")),
            Some(root.join("локализация-build27054636"))
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn done_mark_is_per_build() {
        let dir = std::env::temp_dir().join(format!("ens-patch-mark-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!is_done(&dir, 1));
        mark_done(&dir, 1).unwrap();
        assert!(is_done(&dir, 1) && !is_done(&dir, 2));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn report_lists_every_step() {
        let l = layout(false);
        let steps = plan(&l, &Options::default());
        let results = vec![
            (steps[0].clone(), Outcome::Skipped),
            (steps[1].clone(), Outcome::Done(Duration::from_millis(1500))),
            (steps[2].clone(), Outcome::Failed("нет | файла".into())),
        ];
        let r = report(&l, &results);
        assert!(r.contains("сборка 27063612") && r.contains("не найдена"));
        assert!(r.contains("| `assets-ui` | текстуры интерфейса | готово, 1.5 с |"));
        assert!(r.contains("нет \\| файла"));
    }
}
