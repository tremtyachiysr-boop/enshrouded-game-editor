//! ens-reflect: описания типов игры (статически из `enshrouded.exe`), разбор блобов ресурсов
//! по этим описаниям и печать результата в JSON выгрузки.
//!
//! Форматы описаны в `форматы/типы-в-exe.md`, `ресурс.md`, `json-выгрузки.md`. Крейт не читает
//! архивы игры: он получает байты (exe и блобы ресурсов) и ничего не пишет в файлы игры.

mod compare;
mod error;
mod extract;
mod hash;
mod json;
mod model;
mod parse;
mod pe;
mod registry;
mod types_json;
mod value;

pub use compare::{brief, compare_values, Comparison, Diff};
pub use error::{ReflectError, Result};
pub use extract::{extract_types, extract_types_min, load_registry, MIN_TYPES};
pub use hash::{fnv1a32, guid_text};
pub use json::{format_f64, parse_json, push_string, to_json_string, write_json};
pub use model::{
    flags_text, Attribute, EnumValue, Field, Kind, Name, TypeDef, TypeId, FLAG_HAS_DS, FLAG_NAMES,
};
pub use parse::{Coverage, ParsedResource, ResourceParser};
pub use pe::{Pe, Section};
pub use registry::{FlatField, TypeRegistry};
pub use types_json::{compare_types, registry_json, type_json, TypesComparison};
pub use value::{PrimArray, Value};
