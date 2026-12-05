//! Тесты на синтетических типах и блобах: игра не нужна.

use ens_reflect::{
    compare_types, compare_values, extract_types_min, format_f64, parse_json, registry_json, to_json_string, EnumValue,
    Field, Kind, Name, ReflectError, ResourceParser, TypeDef, TypeId, TypeRegistry, Value,
};

// ------------------------------------------------------------------ построители

#[derive(Default)]
struct B {
    types: Vec<TypeDef>,
}

impl B {
    fn add(&mut self, t: TypeDef) -> TypeId {
        self.types.push(t);
        TypeId(self.types.len() as u32 - 1)
    }

    fn prim(&mut self, name: &str, kind: Kind, size: u32) -> TypeId {
        self.add(TypeDef::new(name, kind, size, size as u16))
    }

    fn strukt(&mut self, name: &str, size: u32, align: u16, parent: Option<TypeId>, fields: &[(&str, TypeId, u64)]) -> TypeId {
        let mut t = TypeDef::new(name, Kind::Struct, size, align);
        t.inner = parent;
        t.field_count = fields.len() as u32;
        t.fields = fields
            .iter()
            .map(|(n, ty, off)| Field { name: Name::from(*n), ty: *ty, offset: *off, attributes: Vec::new() })
            .collect();
        self.add(t)
    }

    fn wrap(&mut self, name: &str, kind: Kind, size: u32, align: u16, inner: TypeId) -> TypeId {
        let mut t = TypeDef::new(name, kind, size, align);
        t.inner = Some(inner);
        self.add(t)
    }

    fn enumeration(&mut self, name: &str, base: TypeId, size: u32, values: &[(&str, i64)]) -> TypeId {
        let mut t = TypeDef::new(name, Kind::Enum, size, size as u16);
        t.inner = Some(base);
        t.field_count = values.len() as u32;
        t.enum_values = values.iter().map(|(n, v)| EnumValue { name: Name::from(*n), value: *v }).collect();
        self.add(t)
    }

    fn build(self) -> TypeRegistry {
        TypeRegistry::new(self.types).expect("реестр")
    }
}

fn hash_of(reg: &TypeRegistry, id: TypeId) -> u32 {
    reg.get(id).qualified_hash
}

fn put32(b: &mut Vec<u8>, off: usize, v: u32) {
    if b.len() < off + 4 {
        b.resize(off + 4, 0);
    }
    b[off..off + 4].copy_from_slice(&v.to_le_bytes());
}

fn put(b: &mut Vec<u8>, off: usize, bytes: &[u8]) {
    if b.len() < off + bytes.len() {
        b.resize(off + bytes.len(), 0);
    }
    b[off..off + bytes.len()].copy_from_slice(bytes);
}

/// Разбирает и сверяет с ожидаемым JSON (включая порядок ключей).
fn expect_value(reg: &TypeRegistry, root: TypeId, blob: &[u8], expected: &str) -> ens_reflect::ParsedResource {
    let mut p = ResourceParser::new(reg);
    let parsed = p.parse(hash_of(reg, root), blob).expect("разбор");
    let want = parse_json(expected.as_bytes()).expect("ожидаемый JSON");
    let cmp = compare_values(&parsed.value, &want, 10);
    assert!(cmp.is_equal(), "расхождения: {:?}\nполучено: {}", cmp.diffs, to_json_string(&parsed.value).unwrap());
    assert!(!cmp.key_order_differs, "порядок ключей");
    parsed
}

// ------------------------------------------------------------------ примитивы

#[test]
fn primitives_and_coverage() {
    let mut b = B::default();
    let boolean = b.prim("keen::bool", Kind::Bool, 1);
    let u8t = b.prim("keen::uint8", Kind::UInt8, 1);
    let i8t = b.prim("keen::sint8", Kind::SInt8, 1);
    let u16t = b.prim("keen::uint16", Kind::UInt16, 2);
    let i16t = b.prim("keen::sint16", Kind::SInt16, 2);
    let u32t = b.prim("keen::uint32", Kind::UInt32, 4);
    let i32t = b.prim("keen::sint32", Kind::SInt32, 4);
    let u64t = b.prim("keen::uint64", Kind::UInt64, 8);
    let i64t = b.prim("keen::sint64", Kind::SInt64, 8);
    let f32t = b.prim("keen::float32", Kind::Float32, 4);
    let alias = b.wrap("keen::Alias", Kind::Typedef, 4, 4, u32t);
    let root = b.strukt(
        "keen::Prims",
        64,
        8,
        None,
        &[
            ("b", boolean, 0),
            ("u8", u8t, 1),
            ("i8", i8t, 2),
            ("u16", u16t, 4),
            ("i16", i16t, 6),
            ("u32", u32t, 8),
            ("i32", i32t, 12),
            ("u64", u64t, 16),
            ("i64", i64t, 24),
            ("f", f32t, 32),
            ("alias", alias, 36),
        ],
    );
    let reg = b.build();
    assert!(reg.check().is_empty(), "{:?}", reg.check());
    let mut blob = vec![0u8; 64];
    blob[0] = 1;
    blob[1] = 200;
    blob[2] = 0xFE; // -2
    put(&mut blob, 4, &65535u16.to_le_bytes());
    put(&mut blob, 6, &(-300i16).to_le_bytes());
    put(&mut blob, 8, &4_000_000_000u32.to_le_bytes());
    put(&mut blob, 12, &(-7i32).to_le_bytes());
    put(&mut blob, 16, &u64::MAX.to_le_bytes());
    put(&mut blob, 24, &i64::MIN.to_le_bytes());
    put(&mut blob, 32, &0.2f32.to_le_bytes());
    put(&mut blob, 36, &42u32.to_le_bytes());
    let parsed = expect_value(
        &reg,
        root,
        &blob,
        r#"{"b": true, "u8": 200, "i8": -2, "u16": 65535, "i16": -300, "u32": 4000000000, "i32": -7,
            "u64": 18446744073709551615, "i64": -9223372036854775808, "f": 0.20000000298023224, "alias": 42}"#,
    );
    // Прочитаны 1+1+1+2+2+4+4+8+8+4+4 = 39 байт; остальные 25 — набивка и хвост, все нули.
    let c = parsed.coverage;
    assert_eq!((c.total, c.read, c.unread_zero, c.unread_nonzero, c.overlap), (64, 39, 25, 0, 0));
    assert!(c.is_complete());
    // Печать: f32 через f64 без округления, 64-битные целые точно.
    let text = to_json_string(&parsed.value).unwrap();
    assert!(text.contains("\"f\": 0.20000000298023224"), "{text}");
    assert!(text.contains("18446744073709551615") && text.contains("-9223372036854775808"));
}

#[test]
fn unread_nonzero_byte_is_reported() {
    let mut b = B::default();
    let u32t = b.prim("keen::uint32", Kind::UInt32, 4);
    let root = b.strukt("keen::Gap", 16, 4, None, &[("a", u32t, 0), ("b", u32t, 8)]);
    let reg = b.build();
    let mut blob = vec![0u8; 16];
    blob[5] = 9; // поле не описано
    let mut p = ResourceParser::new(&reg);
    let r = p.parse(hash_of(&reg, root), &blob).unwrap();
    assert_eq!(r.coverage.unread_nonzero, 1);
    assert!(!r.coverage.is_complete());
    blob[5] = 0;
    assert!(p.parse(hash_of(&reg, root), &blob).unwrap().coverage.is_complete());
}

#[test]
fn blob_shorter_than_type_and_unknown_root() {
    let mut b = B::default();
    let u32t = b.prim("keen::uint32", Kind::UInt32, 4);
    let root = b.strukt("keen::R", 8, 4, None, &[("a", u32t, 0), ("b", u32t, 4)]);
    let reg = b.build();
    let mut p = ResourceParser::new(&reg);
    assert!(matches!(p.parse(hash_of(&reg, root), &[0u8; 7]), Err(ReflectError::Parse(_))));
    assert!(matches!(p.parse(0xDEAD_BEEF, &[0u8; 8]), Err(ReflectError::UnknownType(0xDEAD_BEEF))));
    // Корень — не структура.
    assert!(matches!(p.parse(hash_of(&reg, TypeId(0)), &[0u8; 8]), Err(ReflectError::Parse(_))));
}

// ------------------------------------------------------------------ строки, массивы, необязательные

#[test]
fn strings_arrays_optionals() {
    let mut b = B::default();
    let u32t = b.prim("keen::uint32", Kind::UInt32, 4);
    let u8t = b.prim("keen::uint8", Kind::UInt8, 1);
    let bstr = b.add(TypeDef::new("keen::BlobString", Kind::BlobString, 8, 4));
    let item = b.strukt("keen::Item", 12, 4, None, &[("id", u32t, 0), ("name", bstr, 4)]);
    let arr_items = b.wrap("keen::BlobArray<keen::Item>", Kind::BlobArray, 8, 4, item);
    let arr_u32 = b.wrap("keen::BlobArray<keen::uint32>", Kind::BlobArray, 8, 4, u32t);
    let arr_u8 = b.wrap("keen::BlobArray<keen::uint8>", Kind::BlobArray, 8, 4, u8t);
    let arr_arr = b.wrap("keen::BlobArray<keen::BlobArray<keen::uint32>>", Kind::BlobArray, 8, 4, arr_u32);
    let opt = b.wrap("keen::BlobOptional<keen::uint32>", Kind::BlobOptional, 4, 4, u32t);
    let mut stat = TypeDef::new("keen::StaticArray<keen::uint32,3>", Kind::StaticArray, 12, 4);
    stat.inner = Some(u32t);
    stat.field_count = 3;
    let stat = b.add(stat);
    b.strukt(
        "keen::Root",
        72,
        4,
        None,
        &[
            ("title", bstr, 0),
            ("empty", bstr, 8),
            ("items", arr_items, 16),
            ("nums", arr_u32, 24),
            ("bytes", arr_u8, 32),
            ("opt_no", opt, 40),
            ("opt_yes", opt, 44),
            ("fixed", stat, 48),
            ("nested", arr_arr, 60),
        ],
    );
    let reg = b.build();
    let root = reg.by_qualified_name("keen::Root").unwrap();

    // Раскладка блоба: корень [0,72); дальше блоки.
    let mut blob = vec![0u8; 72];
    // title: "Привет" (12 байт) с адреса 72
    put32(&mut blob, 0, 72 - 0);
    put32(&mut blob, 4, "Привет".len() as u32);
    put(&mut blob, 72, "Привет".as_bytes()); // 72..84
    // empty: rel=0 len=0
    // items: 2 элемента по 12 байт с адреса 84 (84 % 4 == 0): rel = 84 - 16
    put32(&mut blob, 16, 84 - 16);
    put32(&mut blob, 20, 2);
    put32(&mut blob, 84, 1); // id
    put32(&mut blob, 88, 108 - 88); // name: rel от адреса поля 88 -> 108
    put32(&mut blob, 92, 3);
    put32(&mut blob, 96, 2);
    put32(&mut blob, 100, 0); // пустое имя
    put32(&mut blob, 104, 0);
    put(&mut blob, 108, b"abc"); // 108..111
    // nums: 3 числа с адреса 112: rel = 112 - 24
    put32(&mut blob, 24, 112 - 24);
    put32(&mut blob, 28, 3);
    put32(&mut blob, 112, 10);
    put32(&mut blob, 116, 20);
    put32(&mut blob, 120, 30); // 112..124
    // bytes: 4 байта с адреса 124: rel = 124 - 32
    put32(&mut blob, 32, 124 - 32);
    put32(&mut blob, 36, 4);
    put(&mut blob, 124, &[1, 2, 3, 255]); // 124..128
    // opt_no: 0; opt_yes: значение по адресу 128: rel = 128 - 44
    put32(&mut blob, 44, 128 - 44);
    put32(&mut blob, 128, 777); // 128..132
    // fixed: 3 числа на месте
    put32(&mut blob, 48, 5);
    put32(&mut blob, 52, 6);
    put32(&mut blob, 56, 7);
    // nested: два массива с адреса 132: [rel,count] ×2 = 16 байт; внутренние числа с 148
    put32(&mut blob, 60, 132 - 60);
    put32(&mut blob, 64, 2);
    put32(&mut blob, 132, 148 - 132); // первый внутренний: 2 числа с 148
    put32(&mut blob, 136, 2);
    put32(&mut blob, 140, 0); // второй внутренний пуст
    put32(&mut blob, 144, 0);
    put32(&mut blob, 148, 100);
    put32(&mut blob, 152, 200);

    let parsed = expect_value(
        &reg,
        root,
        &blob,
        r#"{"title": "Привет", "empty": "",
            "items": [{"id": 1, "name": "abc"}, {"id": 2, "name": ""}],
            "nums": [10, 20, 30], "bytes": [1, 2, 3, 255],
            "opt_no": null, "opt_yes": 777, "fixed": [5, 6, 7],
            "nested": [[100, 200], []]}"#,
    );
    // Непрочитанные нули: байты 68..72 (хвост корня) и 111 (выравнивание блока строки "abc").
    let c = parsed.coverage;
    assert_eq!(c.unread_nonzero, 0);
    assert_eq!(c.overlap, 0);
    assert_eq!(c.unread_zero, 5, "{c:?}");
    assert_eq!(c.total, 156);
    // Простые массивы хранятся компактно.
    assert!(matches!(parsed.value.get("nums"), Some(Value::Prims(_))));
}

#[test]
fn array_out_of_bounds_and_overlap() {
    let mut b = B::default();
    let u32t = b.prim("keen::uint32", Kind::UInt32, 4);
    let arr = b.wrap("keen::BlobArray<keen::uint32>", Kind::BlobArray, 8, 4, u32t);
    let root = b.strukt("keen::R", 16, 4, None, &[("a", arr, 0), ("b", arr, 8)]);
    let reg = b.build();
    let mut p = ResourceParser::new(&reg);
    // Массив выходит за блоб.
    let mut blob = vec![0u8; 20];
    put32(&mut blob, 0, 16);
    put32(&mut blob, 4, 5);
    assert!(matches!(p.parse(hash_of(&reg, root), &blob), Err(ReflectError::Parse(_))));
    // Огромное число элементов не приводит к выделению памяти.
    put32(&mut blob, 4, u32::MAX);
    assert!(matches!(p.parse(hash_of(&reg, root), &blob), Err(ReflectError::Parse(_))));
    // Два массива указывают на одни и те же байты: повторное чтение.
    let mut blob = vec![0u8; 24];
    put32(&mut blob, 0, 16);
    put32(&mut blob, 4, 2);
    put32(&mut blob, 8, 8);
    put32(&mut blob, 12, 2);
    put32(&mut blob, 16, 1);
    put32(&mut blob, 20, 2);
    let r = p.parse(hash_of(&reg, root), &blob).unwrap();
    assert_eq!(r.coverage.overlap, 8);
    assert!(!r.coverage.is_complete());
}

// ------------------------------------------------------------------ перечисления, маски

#[test]
fn enums_and_bitmasks() {
    let mut b = B::default();
    let u8t = b.prim("keen::uint8", Kind::UInt8, 1);
    let i32t = b.prim("keen::sint32", Kind::SInt32, 4);
    let color = b.enumeration("keen::Color", u8t, 1, &[("Red", 0), ("Green", 1), ("Blue", 2), ("Count", 2)]);
    let signed = b.enumeration("keen::Signed", i32t, 4, &[("Neg", -1), ("Zero", 0)]);
    let flags_enum = b.enumeration("keen::Bit", u8t, 1, &[("A", 0), ("B", 1), ("C", 2), ("D", 7)]);
    let mask = b.wrap("keen::Bitmask8<keen::Bit>", Kind::Bitmask8, 1, 1, flags_enum);
    let root = b.strukt("keen::E", 12, 4, None, &[("c", color, 0), ("m", mask, 1), ("s", signed, 4), ("c2", color, 8)]);
    let reg = b.build();
    let mut blob = vec![0u8; 12];
    blob[0] = 2; // Blue и Count — одно значение: первое имя по таблице
    blob[1] = 0b1000_0101; // A, C, D
    put(&mut blob, 4, &(-1i32).to_le_bytes());
    blob[8] = 99; // значения нет в таблице
    let mut p = ResourceParser::new(&reg);
    let r = p.parse(hash_of(&reg, root), &blob).unwrap();
    let want = parse_json(br#"{"c": "Blue", "m": ["A", "C", "D"], "s": "Neg", "c2": 99}"#).unwrap();
    assert!(compare_values(&r.value, &want, 5).is_equal());
    assert_eq!(r.notes.get("значение перечисления без имени"), Some(&1));
    blob[8] = 0;
    blob[1] = 0;
    let r = p.parse(hash_of(&reg, root), &blob).unwrap();
    assert_eq!(r.value.get("m"), Some(&Value::Array(vec![])), "пустая маска — []");
    // Бит без имени — наблюдение.
    blob[1] = 0b0000_1000;
    let r = p.parse(hash_of(&reg, root), &blob).unwrap();
    assert_eq!(r.notes.get("бит маски без имени"), Some(&1));
}

// ------------------------------------------------------------------ варианты, ссылки

fn variant_registry() -> (TypeRegistry, TypeId) {
    let mut b = B::default();
    let u32t = b.prim("keen::uint32", Kind::UInt32, 4);
    let f32t = b.prim("keen::float32", Kind::Float32, 4);
    let base = b.strukt("keen::Base", 4, 4, None, &[("kind", u32t, 0)]);
    let child = b.strukt("keen::Child", 8, 4, Some(base), &[("x", f32t, 4)]);
    let other = b.strukt("keen::Other", 4, 4, Some(base), &[]);
    let mut v = TypeDef::new("keen::BlobVariant<keen::Base>", Kind::BlobVariant, 12, 4);
    v.inner = Some(base);
    v.variant_types = vec![base, child];
    v.field_count = 2;
    let var = b.add(v);
    let _ = other;
    let root = b.strukt("keen::V", 12, 4, None, &[("v", var, 0)]);
    (b.build(), root)
}

#[test]
fn variants() {
    let (reg, root) = variant_registry();
    let child = reg.by_qualified_name("keen::Child").unwrap();
    // Вариант с настоящим типом Child: значение по (p + 4) + rel.
    let mut blob = vec![0u8; 12];
    put32(&mut blob, 0, hash_of(&reg, child));
    put32(&mut blob, 4, 8); // 4 + 8 = 12
    put32(&mut blob, 8, 8);
    put32(&mut blob, 12, 7);
    put(&mut blob, 16, &1.5f32.to_le_bytes());
    let parsed = expect_value(&reg, root, &blob, r#"{"v": {"$type": "keen::Child", "$value": {"kind": 7, "x": 1.5}}}"#);
    assert!(parsed.coverage.is_complete());
    assert!(parsed.notes.is_empty(), "{:?}", parsed.notes);
    // Пустой вариант — объект базового типа с пустым значением.
    let parsed = expect_value(&reg, root, &[0u8; 12], r#"{"v": {"$type": "keen::Base", "$value": {}}}"#);
    assert!(parsed.coverage.is_complete());
    // Тип из таблицы, но не из списка допустимых — наблюдение, разбор идёт.
    let other = reg.by_qualified_name("keen::Other").unwrap();
    let mut blob = vec![0u8; 16];
    put32(&mut blob, 0, hash_of(&reg, other));
    put32(&mut blob, 4, 8);
    put32(&mut blob, 8, 4);
    put32(&mut blob, 12, 5);
    let r = ResourceParser::new(&reg).parse(hash_of(&reg, root), &blob).unwrap();
    assert_eq!(r.notes.get("тип варианта вне таблицы вариантов"), Some(&1));
    // Неизвестный хеш — ошибка.
    put32(&mut blob, 0, 0x1234_5678);
    assert!(matches!(
        ResourceParser::new(&reg).parse(hash_of(&reg, root), &blob),
        Err(ReflectError::UnknownType(0x1234_5678))
    ));
}

#[test]
fn references_and_guids() {
    let mut b = B::default();
    let target = b.strukt("keen::Target", 4, 4, None, &[]);
    let reference = b.wrap("keen::Reference<keen::Target>", Kind::ObjectReference, 16, 4, target);
    let guid = b.add(TypeDef::new("keen::Guid", Kind::Guid, 16, 4));
    let root = b.strukt("keen::G", 48, 4, None, &[("r", reference, 0), ("g", guid, 16), ("none", reference, 32)]);
    let reg = b.build();
    let g: [u8; 16] = [0x44, 0xC2, 0x7F, 0x5C, 0x54, 0x4E, 0x56, 0x4C, 0x83, 0x8F, 0xF8, 0x35, 0x3C, 0x58, 0x89, 0x17];
    let mut blob = vec![0u8; 48];
    blob[..16].copy_from_slice(&g);
    blob[16..32].copy_from_slice(&g);
    let parsed = expect_value(
        &reg,
        root,
        &blob,
        r#"{"r": "5c7fc244-4e54-4c56-838f-f8353c588917", "g": "5c7fc244-4e54-4c56-838f-f8353c588917", "none": null}"#,
    );
    assert_eq!(parsed.coverage.read, 48);
    assert_eq!(ens_reflect::guid_text(&g), "5c7fc244-4e54-4c56-838f-f8353c588917");
}

#[test]
fn inheritance_orders_parent_fields_first() {
    let mut b = B::default();
    let u32t = b.prim("keen::uint32", Kind::UInt32, 4);
    let parent = b.strukt("keen::Parent", 8, 4, None, &[("p1", u32t, 0), ("p2", u32t, 4)]);
    let child = b.strukt("keen::Child", 16, 4, Some(parent), &[("c1", u32t, 12), ("c0", u32t, 8)]);
    let grand = b.strukt("keen::Grand", 20, 4, Some(child), &[("g", u32t, 16)]);
    let reg = b.build();
    let names: Vec<&str> = reg.flat_fields(grand).iter().map(|f| &*f.name).collect();
    assert_eq!(names, ["p1", "p2", "c1", "c0", "g"]);
    let mut blob = vec![0u8; 20];
    for i in 0..5 {
        put32(&mut blob, i * 4, i as u32 + 1);
    }
    let mut p = ResourceParser::new(&reg);
    let r = p.parse(hash_of(&reg, grand), &blob).unwrap();
    assert_eq!(to_json_string(&r.value).unwrap().lines().filter(|l| l.contains(':')).count(), 5);
    let want = parse_json(br#"{"p1": 1, "p2": 2, "c1": 4, "c0": 3, "g": 5}"#).unwrap();
    let cmp = compare_values(&r.value, &want, 5);
    assert!(cmp.is_equal() && !cmp.key_order_differs);
    // Корневой документ получает три служебных ключа в конце.
    let doc = r.into_document(&reg, "5c7fc244-4e54-4c56-838f-f8353c588917", 3);
    let keys: Vec<&str> = doc.as_object().unwrap().iter().map(|(k, _)| &**k).collect();
    assert_eq!(keys, ["p1", "p2", "c1", "c0", "g", "$type", "$guid", "$part"]);
    assert_eq!(doc.get("$type").and_then(Value::as_str), Some("keen::Grand"));
    assert_eq!(doc.get("$part").and_then(Value::as_u64), Some(3));
}

#[test]
fn ds_kinds_are_refused() {
    let mut b = B::default();
    let u32t = b.prim("keen::uint32", Kind::UInt32, 4);
    let ds = b.wrap("keen::DsArray<keen::uint32>", Kind::DsArray, 40, 8, u32t);
    let root = b.strukt("keen::D", 40, 8, None, &[("a", ds, 0)]);
    let reg = b.build();
    let e = ResourceParser::new(&reg).parse(hash_of(&reg, root), &[0u8; 40]).unwrap_err();
    assert!(e.to_string().contains("DS_"), "{e}");
    assert_eq!(reg.reachable_ds(&[root]), vec![ds]);
}

// ------------------------------------------------------------------ реестр

#[test]
fn registry_lookup_and_checks() {
    let mut b = B::default();
    let u32t = b.prim("keen::uint32", Kind::UInt32, 4);
    let a = b.strukt("keen::ecs::Thing", 4, 4, None, &[("v", u32t, 0)]);
    let c = b.strukt("keen::other::Thing", 4, 4, None, &[("v", u32t, 0)]);
    let reg = b.build();
    assert_eq!(reg.by_qualified_name("keen::ecs::Thing"), Some(a));
    assert_eq!(reg.by_hash(ens_reflect::fnv1a32(b"keen::other::Thing")), Some(c));
    assert_eq!(reg.by_short_name("Thing"), &[a, c]);
    assert!(reg.by_short_name("Nothing").is_empty());
    assert_eq!(reg.by_qualified_name("Thing"), None);
    assert_eq!(reg.get(a).namespace, ["keen", "ecs"]);
    assert!(reg.check().is_empty());

    // Нарушение: поле выходит за размер структуры.
    let mut b = B::default();
    let u32t = b.prim("keen::uint32", Kind::UInt32, 4);
    b.strukt("keen::Bad", 4, 4, None, &[("v", u32t, 4)]);
    let problems = b.build().check();
    assert!(problems.iter().any(|p| p.contains("выходит за размер")), "{problems:?}");

    // Ссылка за пределы списка и повтор имени — ошибки построения.
    let mut t = TypeDef::new("keen::X", Kind::Typedef, 4, 4);
    t.inner = Some(TypeId(9));
    assert!(matches!(TypeRegistry::new(vec![t]), Err(ReflectError::Inconsistent(_))));
    let dup = vec![TypeDef::new("keen::A", Kind::UInt8, 1, 1), TypeDef::new("keen::A", Kind::UInt8, 1, 1)];
    assert!(matches!(TypeRegistry::new(dup), Err(ReflectError::Inconsistent(_))));
}

// ------------------------------------------------------------------ JSON

#[test]
fn float_text() {
    // Кратчайшая запись f64, читающаяся обратно; f32 0.2 печатается как f64.
    assert_eq!(format_f64(0.2f32 as f64), "0.20000000298023224");
    assert_eq!(format_f64(1.0), "1.0");
    assert_eq!(format_f64(-0.0), "-0.0");
    assert_eq!(format_f64(0.0), "0.0");
    assert_eq!(format_f64(99999.0), "99999.0");
    assert_eq!(format_f64(-2.5), "-2.5");
    assert_eq!(format_f64(1e16), "10000000000000000.0");
    assert_eq!(format_f64(0.000012272390449652448), "0.000012272390449652448");
    assert_eq!(format_f64(2.2351741790771484e-8), "2.2351741790771484e-8");
    assert_eq!(format_f64(-2.9802322387695312e-8), "-2.9802322387695312e-8");
    assert_eq!(format_f64(1e-5), "0.00001");
    // Число ровно посередине между двумя кратчайшими записями: берётся чётная последняя цифра.
    assert_eq!(format_f64(-0.7504348754882812_5f64), "-0.7504348754882812");
    assert_eq!(format_f64(0.6888198852539062_5f64), "0.6888198852539062");
    assert_eq!(format_f64(-0.9843521118164062_5f64), "-0.9843521118164062");
    // Любая запись читается обратно в то же число.
    for x in [0.1f32 as f64, 1.0e-7, 123456.789, 3.4028234663852886e38, 1.17549435e-38, 5e-324] {
        assert_eq!(format_f64(x).parse::<f64>().unwrap(), x, "{x:e}");
    }
}

#[test]
fn json_print_format() {
    let mut o = Value::object();
    o.push("a", Value::UInt(1));
    o.push("e", Value::Array(vec![]));
    o.push("o", Value::object());
    o.push("s", Value::str("кв\"\\\n\u{1}"));
    o.push("l", Value::Array(vec![Value::Int(-1), Value::Null, Value::Bool(false)]));
    let text = to_json_string(&o).unwrap();
    let want = "{\n  \"a\": 1,\n  \"e\": [],\n  \"o\": {},\n  \"s\": \"кв\\\"\\\\\\n\\u0001\",\n  \"l\": [\n    -1,\n    null,\n    false\n  ]\n}";
    assert_eq!(text, want);
    // NaN и бесконечность не печатаются.
    assert!(to_json_string(&Value::F32(f32::NAN)).is_err());
    assert!(to_json_string(&Value::Float(f64::INFINITY)).is_err());
    // Разбор обратно сохраняет порядок и точные целые.
    let back = parse_json(text.as_bytes()).unwrap();
    assert_eq!(back.as_object().unwrap().iter().map(|(k, _)| &**k).collect::<Vec<_>>(), ["a", "e", "o", "s", "l"]);
    let big = parse_json(b"[18446744073709551615, -9223372036854775808, 1.0, -0.0, 1e-8, \"\\u00e9\\ud83d\\ude00\"]").unwrap();
    assert_eq!(big.array_item(0).unwrap().as_u64(), Some(u64::MAX));
    assert_eq!(big.array_item(1).unwrap().as_i64(), Some(i64::MIN));
    assert!(matches!(*big.array_item(2).unwrap(), Value::Float(x) if x == 1.0));
    assert!(matches!(*big.array_item(3).unwrap(), Value::Float(x) if x == 0.0 && x.is_sign_negative()));
    assert_eq!(big.array_item(5).unwrap().as_str(), Some("é😀"));
    assert!(parse_json(b"{\"a\": 1,}").is_err());
    assert!(parse_json(b"[1 2]").is_err());
    assert!(parse_json(b"[1] x").is_err());
}

// ------------------------------------------------------------------ правила сравнения

fn eq(a: &str, b: &str) -> bool {
    compare_values(&parse_json(a.as_bytes()).unwrap(), &parse_json(b.as_bytes()).unwrap(), 5).is_equal()
}

#[test]
fn compare_rules() {
    // Объект: набор ключей; порядок не важен, но считается отдельно.
    assert!(eq(r#"{"a": 1, "b": 2}"#, r#"{"b": 2, "a": 1}"#));
    let c = compare_values(
        &parse_json(br#"{"a": 1, "b": 2}"#).unwrap(),
        &parse_json(br#"{"b": 2, "a": 1}"#).unwrap(),
        5,
    );
    assert!(c.key_order_differs && c.is_equal());
    assert!(!eq(r#"{"a": 1}"#, r#"{"a": 1, "b": 2}"#));
    assert!(!eq(r#"{"a": 1, "b": 2}"#, r#"{"a": 1}"#));
    // Массив: длина и порядок.
    assert!(eq("[1, 2, 3]", "[1, 2, 3]"));
    assert!(!eq("[1, 2, 3]", "[1, 3, 2]"));
    assert!(!eq("[1, 2]", "[1, 2, 3]"));
    // Строка, логическое, null — точно.
    assert!(eq(r#""a""#, r#""a""#) && !eq(r#""a""#, r#""A""#));
    assert!(eq("true", "true") && !eq("true", "false"));
    assert!(eq("null", "null") && !eq("null", "false") && !eq("null", r#""""#));
    // Целые — точно, до 64 бит.
    assert!(eq("18446744073709551615", "18446744073709551615"));
    assert!(!eq("18446744073709551615", "18446744073709551614"));
    assert!(!eq("9007199254740993", "9007199254740992"));
    assert!(eq("-5", "-5") && !eq("5", "-5"));
    // Целое и дробное — разные виды, даже при равном значении.
    assert!(!eq("1", "1.0"));
    // Дробные: после приведения к f32 по битам, -0 и 0 различаются, NaN равен NaN.
    let f = |x: f32| Value::F32(x);
    let r = |x: f64| Value::Float(x);
    assert!(compare_values(&f(0.2), &r(0.2f32 as f64), 1).is_equal());
    // Приведение к типу поля: f64 0.2 после приведения к f32 — то же число.
    assert!(compare_values(&f(0.2), &r(0.2f64), 1).is_equal());
    assert!(!compare_values(&f(0.2), &r(0.25), 1).is_equal());
    assert!(!compare_values(&f(0.0), &r(-0.0), 1).is_equal());
    assert!(compare_values(&f(-0.0), &r(-0.0), 1).is_equal());
    assert!(compare_values(&f(f32::NAN), &r(f64::NAN), 1).is_equal());
    assert!(compare_values(&r(f64::NAN), &r(f64::NAN), 1).is_equal());
    assert!(!compare_values(&r(0.1), &r(f64::from_bits(0.1f64.to_bits() + 1)), 1).is_equal());
    // Знаковые и беззнаковые целые одного значения равны.
    assert!(compare_values(&Value::Int(5), &Value::UInt(5), 1).is_equal());
    // Путь расхождения и компактные массивы.
    let mine = Value::Prims(ens_reflect::PrimArray::U32(vec![1, 2, 3]));
    let theirs = parse_json(b"[1, 9, 3]").unwrap();
    let c = compare_values(&mine, &theirs, 5);
    assert_eq!(c.diffs.len(), 1);
    assert_eq!(c.diffs[0].path, "[1]");
    let mine = parse_json(br#"{"a": {"b": [1, {"c": 2}]}}"#).unwrap();
    let theirs = parse_json(br#"{"a": {"b": [1, {"c": 3}]}}"#).unwrap();
    assert_eq!(compare_values(&mine, &theirs, 5).diffs[0].path, ".a.b[1].c");
    // Ограничение числа записанных расхождений.
    let many = parse_json(b"[0,0,0,0,0,0,0,0,0,0]").unwrap();
    let other = parse_json(b"[1,1,1,1,1,1,1,1,1,1]").unwrap();
    let c = compare_values(&many, &other, 3);
    assert_eq!(c.diffs.len(), 3);
    assert!(c.diff_count >= 3);
}

// ------------------------------------------------------------------ извлечение из синтетического PE

/// Мини-PE64 с одной секцией `.rdata` и двумя записями типов.
fn fake_exe() -> Vec<u8> {
    const BASE: u64 = 0x1_4000_0000;
    const RVA: u64 = 0x1000;
    const RAW: usize = 0x200;
    let mut rdata = vec![0u8; 0x1000];
    let va = |o: usize| BASE + RVA + o as u64;
    // Строки с NUL: смещения внутри секции.
    let strings = [
        ("keen", 0x000usize),
        ("uint32", 0x010),
        ("keen::uint32", 0x020),
        ("Foo", 0x040),
        ("keen::Foo", 0x050),
        ("value", 0x070),
    ];
    for (s, o) in strings {
        rdata[o..o + s.len()].copy_from_slice(s.as_bytes());
    }
    let w64 = |r: &mut Vec<u8>, o: usize, v: u64| r[o..o + 8].copy_from_slice(&v.to_le_bytes());
    // Узел пространства имён: строка "keen" (0x00, 4) + родитель 0 — по смещению 0x80.
    w64(&mut rdata, 0x80, va(0));
    w64(&mut rdata, 0x88, 4);
    w64(&mut rdata, 0x90, 0);
    // Запись uint32 по 0x100.
    let rec = |r: &mut Vec<u8>, at: usize, name: (usize, usize), qual: (usize, usize), kind: u8, size: u32, fcount: u32| {
        w64(r, at, va(name.0));
        w64(r, at + 8, name.1 as u64);
        w64(r, at + 0x10, va(name.0));
        w64(r, at + 0x18, name.1 as u64);
        w64(r, at + 0x20, va(qual.0));
        w64(r, at + 0x28, qual.1 as u64);
        w64(r, at + 0x30, va(0x80));
        r[at + 0x40..at + 0x44].copy_from_slice(&size.to_le_bytes());
        r[at + 0x44..at + 0x46].copy_from_slice(&4u16.to_le_bytes());
        r[at + 0x46..at + 0x48].copy_from_slice(&4u16.to_le_bytes());
        r[at + 0x48..at + 0x4C].copy_from_slice(&fcount.to_le_bytes());
        r[at + 0x4C] = kind;
        let h = ens_reflect::fnv1a32(&r[qual.0..qual.0 + qual.1].to_vec());
        r[at + 0x50..at + 0x54].copy_from_slice(&h.to_le_bytes());
        r[at + 0x54..at + 0x58].copy_from_slice(&0xABCDu32.to_le_bytes());
    };
    rec(&mut rdata, 0x100, (0x10, 6), (0x20, 12), 6, 4, 0);
    rec(&mut rdata, 0x200, (0x40, 3), (0x50, 9), 18, 4, 1);
    // Таблица полей Foo по 0x300: имя "value", тип uint32, смещение 0.
    w64(&mut rdata, 0x300, va(0x70));
    w64(&mut rdata, 0x308, 5);
    w64(&mut rdata, 0x310, va(0x100));
    w64(&mut rdata, 0x318, 0);
    w64(&mut rdata, 0x200 + 0x58, va(0x300));

    let mut exe = vec![0u8; RAW];
    exe[0..2].copy_from_slice(b"MZ");
    exe[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    exe[0x80..0x84].copy_from_slice(b"PE\0\0");
    exe[0x86..0x88].copy_from_slice(&1u16.to_le_bytes()); // секций
    exe[0x94..0x96].copy_from_slice(&240u16.to_le_bytes()); // размер необязательного заголовка
    let opt = 0x98;
    exe[opt..opt + 2].copy_from_slice(&0x20Bu16.to_le_bytes());
    exe[opt + 24..opt + 32].copy_from_slice(&BASE.to_le_bytes());
    let sec = opt + 240;
    exe.resize(sec + 40, 0);
    exe[sec..sec + 6].copy_from_slice(b".rdata");
    exe[sec + 8..sec + 12].copy_from_slice(&(rdata.len() as u32).to_le_bytes());
    exe[sec + 12..sec + 16].copy_from_slice(&(RVA as u32).to_le_bytes());
    exe[sec + 16..sec + 20].copy_from_slice(&(rdata.len() as u32).to_le_bytes());
    exe[sec + 20..sec + 24].copy_from_slice(&(RAW as u32).to_le_bytes());
    exe.resize(RAW, 0);
    exe.extend_from_slice(&rdata);
    exe
}

#[test]
fn extract_from_synthetic_exe() {
    let exe = fake_exe();
    let types = extract_types_min(&exe, 2).expect("извлечение");
    assert_eq!(types.len(), 2);
    let uint32 = types.iter().position(|t| t.qualified_name == "keen::uint32").expect("uint32");
    let foo = types.iter().find(|t| t.qualified_name == "keen::Foo").expect("Foo");
    assert_eq!((foo.kind, foo.size, foo.fields.len()), (Kind::Struct, 4, 1));
    assert_eq!(&*foo.fields[0].name, "value");
    assert_eq!(foo.fields[0].ty, TypeId(uint32 as u32));
    assert_eq!(foo.namespace, ["keen"]);
    assert_eq!(foo.name, "Foo");
    assert_eq!(foo.internal_hash, 0xABCD);
    assert_eq!(foo.qualified_hash, ens_reflect::fnv1a32(b"keen::Foo"));
    let reg = TypeRegistry::new(types).unwrap();
    assert!(reg.check().is_empty(), "{:?}", reg.check());
    // Разбор по найденным типам.
    let r = ResourceParser::new(&reg)
        .parse(ens_reflect::fnv1a32(b"keen::Foo"), &9u32.to_le_bytes())
        .unwrap();
    assert_eq!(r.value.get("value").and_then(Value::as_u64), Some(9));
    // Слишком мало записей — отказ с понятным текстом; не PE — отказ.
    match extract_types_min(&exe, 3) {
        Err(ReflectError::Layout(s)) => assert!(s.contains("только 2"), "{s}"),
        other => panic!("{other:?}"),
    }
    assert!(matches!(extract_types_min(b"not an exe", 1), Err(ReflectError::BadPe(_))));
    // Испорченный хеш: запись перестаёт находиться.
    let mut bad = exe.clone();
    let at = 0x200 + 0x200 + 0x50;
    bad[at] ^= 0xFF;
    assert!(extract_types_min(&bad, 2).is_err());
}

#[test]
fn types_json_and_comparison() {
    let exe = fake_exe();
    let reg = TypeRegistry::new(extract_types_min(&exe, 2).unwrap()).unwrap();
    let doc = registry_json(&reg, Some("1|test"));
    assert_eq!(doc.get("typeCount").and_then(Value::as_u64), Some(2));
    let text = to_json_string(&doc).unwrap();
    let back = parse_json(text.as_bytes()).unwrap();
    assert!(compare_values(&doc, &back, 3).is_equal());

    // Эталон в формате reflection_data.json: поля и атрибуты словарями, ссылки номерами.
    let reference = format!(
        r#"{{"version": "1|test", "types": [
        {{"index": 0, "name": "uint32", "impactName": "uint32", "qualifiedName": "keen::uint32", "namespace": ["keen"],
          "size": 4, "alignment": 4, "elementAlignment": 4, "fieldCount": 0, "primitiveType": "UINT32", "flags": "",
          "nameHash": {nh0}, "impactHash": {nh0}, "qualifiedHash": {qh0}, "internalHash": 43981}},
        {{"index": 1, "name": "Foo", "impactName": "Foo", "qualifiedName": "keen::Foo", "namespace": ["keen"],
          "size": 4, "alignment": 4, "elementAlignment": 4, "fieldCount": 1, "primitiveType": "STRUCT", "flags": "",
          "nameHash": {nh1}, "impactHash": {nh1}, "qualifiedHash": {qh1}, "internalHash": 43981,
          "structFields": {{"value": {{"name": "value", "type": 0, "dataOffset": 0}}}}}}]}}"#,
        nh0 = ens_reflect::fnv1a32(b"uint32"),
        qh0 = ens_reflect::fnv1a32(b"keen::uint32"),
        nh1 = ens_reflect::fnv1a32(b"Foo"),
        qh1 = ens_reflect::fnv1a32(b"keen::Foo"),
    );
    let refv = parse_json(reference.as_bytes()).unwrap();
    let cmp = compare_types(&reg, &refv, 10).unwrap();
    assert!(cmp.is_equal(), "{:?}", cmp.mismatches);
    assert_eq!((cmp.matched, cmp.mine, cmp.reference), (2, 2, 2));
    // Изменённое смещение поля и лишний тип в эталоне замечаются.
    let broken = reference.replace("\"dataOffset\": 0", "\"dataOffset\": 4").replace("\"index\": 0,", "\"index\": 0, \"x\": 1,");
    let cmp = compare_types(&reg, &parse_json(broken.as_bytes()).unwrap(), 10).unwrap();
    assert!(!cmp.is_equal());
    assert_eq!(cmp.mismatch_counts.get("поле"), Some(&1));
    let fewer = reference.replace("\"qualifiedHash\": ", "\"qualifiedHashX\": ");
    let cmp = compare_types(&reg, &parse_json(fewer.as_bytes()).unwrap(), 10).unwrap();
    assert_eq!(cmp.only_mine.len(), 2);
}
