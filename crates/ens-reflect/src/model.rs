//! Модель описаний типов: то, что нужно для разбора ресурсов и сверки.

use std::sync::Arc;

/// Имя поля или значения перечисления: дёшево копируется в дерево значений.
pub type Name = Arc<str>;

/// Номер типа в `TypeRegistry` (порядок записей в exe, не нумерация какой-либо программы).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct TypeId(pub u32);

/// Вид типа (`primitiveType`); коды — из `типы-в-exe.md`, п. 4.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Bool,
    UInt8,
    SInt8,
    UInt16,
    SInt16,
    UInt32,
    SInt32,
    UInt64,
    SInt64,
    Float32,
    Enum,
    Bitmask8,
    Bitmask16,
    Bitmask32,
    Bitmask64,
    Typedef,
    Struct,
    StaticArray,
    DsArray,
    DsString,
    DsOptional,
    DsVariant,
    BlobArray,
    BlobString,
    BlobOptional,
    BlobVariant,
    ObjectReference,
    Guid,
}

const KINDS: [(u8, Kind, &str); 28] = [
    (1, Kind::Bool, "BOOL"),
    (2, Kind::UInt8, "UINT8"),
    (3, Kind::SInt8, "SINT8"),
    (4, Kind::UInt16, "UINT16"),
    (5, Kind::SInt16, "SINT16"),
    (6, Kind::UInt32, "UINT32"),
    (7, Kind::SInt32, "SINT32"),
    (8, Kind::UInt64, "UINT64"),
    (9, Kind::SInt64, "SINT64"),
    (10, Kind::Float32, "FLOAT32"),
    (12, Kind::Enum, "ENUM"),
    (13, Kind::Bitmask8, "BITMASK8"),
    (14, Kind::Bitmask16, "BITMASK16"),
    (15, Kind::Bitmask32, "BITMASK32"),
    (16, Kind::Bitmask64, "BITMASK64"),
    (17, Kind::Typedef, "TYPEDEF"),
    (18, Kind::Struct, "STRUCT"),
    (19, Kind::StaticArray, "STATIC_ARRAY"),
    (20, Kind::DsArray, "DS_ARRAY"),
    (21, Kind::DsString, "DS_STRING"),
    (22, Kind::DsOptional, "DS_OPTIONAL"),
    (23, Kind::DsVariant, "DS_VARIANT"),
    (24, Kind::BlobArray, "BLOB_ARRAY"),
    (25, Kind::BlobString, "BLOB_STRING"),
    (26, Kind::BlobOptional, "BLOB_OPTIONAL"),
    (27, Kind::BlobVariant, "BLOB_VARIANT"),
    (28, Kind::ObjectReference, "OBJECT_REFERENCE"),
    (29, Kind::Guid, "GUID"),
];

impl Kind {
    pub fn from_code(code: u8) -> Option<Kind> {
        KINDS.iter().find(|k| k.0 == code).map(|k| k.1)
    }

    pub fn code(self) -> u8 {
        KINDS.iter().find(|k| k.1 == self).map(|k| k.0).unwrap_or(0)
    }

    /// Название вида, как в `reflection_data.json`.
    pub fn name(self) -> &'static str {
        KINDS.iter().find(|k| k.1 == self).map(|k| k.2).unwrap_or("?")
    }

    /// Простое число (BOOL, целые, FLOAT32).
    pub fn is_primitive(self) -> bool {
        matches!(
            self,
            Kind::Bool
                | Kind::UInt8
                | Kind::SInt8
                | Kind::UInt16
                | Kind::SInt16
                | Kind::UInt32
                | Kind::SInt32
                | Kind::UInt64
                | Kind::SInt64
                | Kind::Float32
        )
    }

    /// Целое со знаком.
    pub fn is_signed_int(self) -> bool {
        matches!(self, Kind::SInt8 | Kind::SInt16 | Kind::SInt32 | Kind::SInt64)
    }
}

/// Биты флагов типа и их названия (`типы-в-exe.md`, п. 4).
pub const FLAG_NAMES: [(u8, &str); 8] = [
    (0x01, "HAS_DS"),
    (0x02, "HAS_BLOB_ARRAY"),
    (0x04, "HAS_BLOB_STRING"),
    (0x08, "HAS_BLOB_OPTIONAL"),
    (0x10, "HAS_BLOB_VARIANT"),
    (0x20, "IS_GPU_UNIFORM"),
    (0x40, "IS_GPU_STORAGE"),
    (0x80, "IS_GPU_CONSTANT"),
];

pub const FLAG_HAS_DS: u8 = 0x01;

/// Флаги строкой через ` | ` в порядке возрастания бита (как в эталоне); пусто при 0.
pub fn flags_text(flags: u8) -> String {
    FLAG_NAMES.iter().filter(|(b, _)| flags & b != 0).map(|(_, n)| *n).collect::<Vec<_>>().join(" | ")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attribute {
    pub name: String,
    pub namespace: Vec<String>,
    /// Тип значения; `None` — атрибут-флаг без значения.
    pub value_type: Option<TypeId>,
    /// Текст значения; `None` при нулевой длине.
    pub value: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub name: Name,
    pub ty: TypeId,
    /// Смещение от начала всей структуры (не от конца родителя).
    pub offset: u64,
    pub attributes: Vec<Attribute>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnumValue {
    pub name: Name,
    pub value: i64,
}

/// Описание одного типа.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeDef {
    pub name: String,
    pub impact_name: String,
    pub qualified_name: String,
    pub namespace: Vec<String>,
    /// STRUCT — родитель; ENUM — базовый тип; TYPEDEF — оригинал; массивы, необязательные,
    /// ссылки, варианты — тип элемента, значения, цели, базы.
    pub inner: Option<TypeId>,
    pub size: u32,
    pub alignment: u16,
    pub element_alignment: u16,
    /// Смысл зависит от вида (`типы-в-exe.md`, п. 5).
    pub field_count: u32,
    pub kind: Kind,
    pub flags: u8,
    pub qualified_hash: u32,
    pub internal_hash: u32,
    /// Собственные поля структуры (без родительских).
    pub fields: Vec<Field>,
    pub enum_values: Vec<EnumValue>,
    /// Типы, допустимые в варианте; первый — базовый.
    pub variant_types: Vec<TypeId>,
    pub default_value: Option<Vec<u8>>,
    pub attributes: Vec<Attribute>,
}

impl TypeDef {
    /// Тип без полей и ссылок с заданными именем и видом — для тестов и построителей.
    pub fn new(qualified_name: &str, kind: Kind, size: u32, alignment: u16) -> Self {
        let mut parts: Vec<&str> = qualified_name.split("::").collect();
        let name = parts.pop().unwrap_or("").to_string();
        TypeDef {
            impact_name: name.clone(),
            name,
            qualified_name: qualified_name.to_string(),
            namespace: parts.into_iter().map(String::from).collect(),
            inner: None,
            size,
            alignment,
            element_alignment: alignment,
            field_count: 0,
            kind,
            flags: 0,
            qualified_hash: crate::hash::fnv1a32(qualified_name.as_bytes()),
            internal_hash: 0,
            fields: Vec::new(),
            enum_values: Vec::new(),
            variant_types: Vec::new(),
            default_value: None,
            attributes: Vec::new(),
        }
    }

    pub fn name_hash(&self) -> u32 {
        crate::hash::fnv1a32(self.name.as_bytes())
    }

    pub fn impact_hash(&self) -> u32 {
        crate::hash::fnv1a32(self.impact_name.as_bytes())
    }
}
