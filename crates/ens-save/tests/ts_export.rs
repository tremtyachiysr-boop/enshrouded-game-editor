//! Описание модели для TypeScript: `src/core/save/model.gen.ts` в программе.
//! Обновить: `cargo test -p ens-save --features ts --test ts_export`.
//! Без переменной `ENS_TS_WRITE=1` тест только сверяет файл с моделью.

use ens_save::*;
use ts_rs::TS;

fn generated() -> String {
    let decls = [
        SaveFile::decl(),
        Block::decl(),
        Body::decl(),
        Character::decl(),
        Appearance::decl(),
        SkillNode::decl(),
        Effect::decl(),
        Frozen::decl(),
        Directory::decl(),
        Item::decl(),
        KnownItem::decl(),
        Durability::decl(),
        Upgrades::decl(),
        Gem::decl(),
        Knowledge::decl(),
        KnowledgeEntry::decl(),
        CharacterData::decl(),
        Voiceover::decl(),
        VoiceRecord::decl(),
    ];
    let mut out = String::from(
        "// Создано из модели ens-save (crates/ens-save/src/model.rs); руками не править.\n\
         // Обновить: cargo test -p ens-save --features ts --test ts_export (с ENS_TS_WRITE=1).\n\n",
    );
    for d in decls {
        out.push_str("export ");
        out.push_str(&d);
        out.push_str("\n\n");
    }
    out.push_str("export type SaveModel = SaveFile;\n");
    out
}

#[test]
fn model_ts_is_up_to_date() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../src/core/save/model.gen.ts");
    let text = generated();
    if std::env::var("ENS_TS_WRITE").as_deref() == Ok("1") {
        std::fs::write(path, &text).unwrap();
    }
    let on_disk = std::fs::read_to_string(path).unwrap_or_default().replace("\r\n", "\n");
    assert_eq!(on_disk, text, "model.gen.ts устарел: перегенерировать с ENS_TS_WRITE=1");
}
