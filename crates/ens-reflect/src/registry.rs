//! Реестр типов: поиск по хешу и именам, производные таблицы для разбора.

use std::collections::HashMap;

use crate::error::{ReflectError, Result};
use crate::model::{Kind, Name, TypeDef, TypeId, FLAG_HAS_DS};

/// Поле структуры с учётом родителей; тип уже без TYPEDEF.
#[derive(Clone, Debug)]
pub struct FlatField {
    pub name: Name,
    pub offset: u64,
    pub ty: TypeId,
}

pub struct TypeRegistry {
    types: Vec<TypeDef>,
    by_hash: HashMap<u32, TypeId>,
    by_qualified: HashMap<String, TypeId>,
    by_short: HashMap<String, Vec<TypeId>>,
    /// Тип с раскрытыми TYPEDEF.
    resolved: Vec<TypeId>,
    flat: Vec<Vec<FlatField>>,
    /// Для перечислений: значение → номер первого имени в таблице.
    enum_first: Vec<Option<HashMap<i64, u32>>>,
}

impl TypeRegistry {
    /// Строит реестр из типов; ссылки (`TypeId`) — номера в этом же списке.
    pub fn new(types: Vec<TypeDef>) -> Result<Self> {
        let bad = |s: String| ReflectError::Inconsistent(s);
        let n = types.len() as u32;
        let check_ref = |t: &TypeDef, r: TypeId, what: &str| -> Result<()> {
            if r.0 >= n {
                return Err(bad(format!("{}: ссылка {} ({what}) за пределами списка типов", t.qualified_name, r.0)));
            }
            Ok(())
        };
        let mut by_hash = HashMap::with_capacity(types.len());
        let mut by_qualified = HashMap::with_capacity(types.len());
        let mut by_short: HashMap<String, Vec<TypeId>> = HashMap::new();
        for (i, t) in types.iter().enumerate() {
            let id = TypeId(i as u32);
            if let Some(r) = t.inner {
                check_ref(t, r, "inner")?;
            }
            for f in &t.fields {
                check_ref(t, f.ty, "тип поля")?;
                for a in &f.attributes {
                    if let Some(v) = a.value_type {
                        check_ref(t, v, "тип значения атрибута")?;
                    }
                }
            }
            for v in &t.variant_types {
                check_ref(t, *v, "таблица вариантов")?;
            }
            for a in &t.attributes {
                if let Some(v) = a.value_type {
                    check_ref(t, v, "тип значения атрибута")?;
                }
            }
            if by_hash.insert(t.qualified_hash, id).is_some() {
                return Err(bad(format!("хеш {:08x} встречается у двух типов ({})", t.qualified_hash, t.qualified_name)));
            }
            if by_qualified.insert(t.qualified_name.clone(), id).is_some() {
                return Err(bad(format!("полное имя {} встречается дважды", t.qualified_name)));
            }
            by_short.entry(t.name.clone()).or_default().push(id);
        }
        // TYPEDEF → оригинал.
        let mut resolved = Vec::with_capacity(types.len());
        for (i, t0) in types.iter().enumerate() {
            let mut id = TypeId(i as u32);
            let mut t = t0;
            let mut steps = 0;
            while t.kind == Kind::Typedef {
                let Some(next) = t.inner else {
                    return Err(bad(format!("{}: у TYPEDEF нет оригинала", t.qualified_name)));
                };
                id = next;
                t = &types[next.0 as usize];
                steps += 1;
                if steps > 64 {
                    return Err(bad(format!("{}: цепочка TYPEDEF не кончается", t0.qualified_name)));
                }
            }
            resolved.push(id);
        }
        let mut reg = TypeRegistry {
            types,
            by_hash,
            by_qualified,
            by_short,
            resolved,
            flat: Vec::new(),
            enum_first: Vec::new(),
        };
        reg.build_flat()?;
        reg.build_enums();
        Ok(reg)
    }

    fn build_flat(&mut self) -> Result<()> {
        let n = self.types.len();
        let mut flat: Vec<Option<Vec<FlatField>>> = vec![None; n];
        for i in 0..n {
            if self.types[i].kind == Kind::Struct {
                self.flat_of(i, &mut flat, 0)?;
            }
        }
        self.flat = flat.into_iter().map(|f| f.unwrap_or_default()).collect();
        Ok(())
    }

    fn flat_of(&self, i: usize, memo: &mut Vec<Option<Vec<FlatField>>>, depth: usize) -> Result<()> {
        if memo[i].is_some() {
            return Ok(());
        }
        let t = &self.types[i];
        if depth > 256 {
            return Err(ReflectError::Inconsistent(format!("{}: цепочка родителей не кончается", t.qualified_name)));
        }
        let mut out = Vec::new();
        if let Some(p) = t.inner {
            let pt = &self.types[p.0 as usize];
            if pt.kind != Kind::Struct {
                return Err(ReflectError::Inconsistent(format!(
                    "{}: родитель {} не структура",
                    t.qualified_name, pt.qualified_name
                )));
            }
            self.flat_of(p.0 as usize, memo, depth + 1)?;
            out.extend(memo[p.0 as usize].as_ref().expect("родитель только что разобран").iter().cloned());
        }
        for f in &t.fields {
            out.push(FlatField { name: f.name.clone(), offset: f.offset, ty: self.resolved[f.ty.0 as usize] });
        }
        memo[i] = Some(out);
        Ok(())
    }

    fn build_enums(&mut self) {
        self.enum_first = self
            .types
            .iter()
            .map(|t| {
                if t.kind != Kind::Enum {
                    return None;
                }
                let mut m = HashMap::with_capacity(t.enum_values.len());
                for (i, v) in t.enum_values.iter().enumerate() {
                    // При одинаковых значениях берётся первое имя по порядку таблицы.
                    m.entry(v.value).or_insert(i as u32);
                }
                Some(m)
            })
            .collect();
    }

    pub fn len(&self) -> usize {
        self.types.len()
    }

    pub fn is_empty(&self) -> bool {
        self.types.is_empty()
    }

    pub fn get(&self, id: TypeId) -> &TypeDef {
        &self.types[id.0 as usize]
    }

    pub fn types(&self) -> &[TypeDef] {
        &self.types
    }

    pub fn iter(&self) -> impl Iterator<Item = (TypeId, &TypeDef)> {
        self.types.iter().enumerate().map(|(i, t)| (TypeId(i as u32), t))
    }

    /// По `qualifiedHash` (хеш типа из ключа ресурса).
    pub fn by_hash(&self, hash: u32) -> Option<TypeId> {
        self.by_hash.get(&hash).copied()
    }

    /// По полному имени (`keen::ItemInfo`).
    pub fn by_qualified_name(&self, name: &str) -> Option<TypeId> {
        self.by_qualified.get(name).copied()
    }

    /// По короткому имени (`ItemInfo`); имена могут повторяться, поэтому список.
    pub fn by_short_name(&self, name: &str) -> &[TypeId] {
        self.by_short.get(name).map_or(&[], |v| v.as_slice())
    }

    /// Тип с раскрытыми TYPEDEF.
    pub fn resolve(&self, id: TypeId) -> TypeId {
        self.resolved[id.0 as usize]
    }

    /// Поля структуры: родительские, затем собственные.
    pub fn flat_fields(&self, id: TypeId) -> &[FlatField] {
        &self.flat[id.0 as usize]
    }

    /// Имя значения перечисления (первое при повторах); `None`, если значения нет.
    pub fn enum_name(&self, id: TypeId, value: i64) -> Option<&Name> {
        let i = self.enum_first[id.0 as usize].as_ref()?.get(&value)?;
        Some(&self.types[id.0 as usize].enum_values[*i as usize].name)
    }

    /// Самопроверка без эталона (`типы-в-exe.md`, п. 8, пункты 2, 5, 6). Пустой список — всё в порядке.
    pub fn check(&self) -> Vec<String> {
        const MAX: usize = 50;
        let mut p: Vec<String> = Vec::new();
        let mut add = |s: String| {
            if p.len() < MAX {
                p.push(s);
            }
        };
        for (id, t) in self.iter() {
            let qn = &t.qualified_name;
            let mut joined = t.namespace.join("::");
            if !joined.is_empty() {
                joined.push_str("::");
            }
            joined.push_str(&t.name);
            if &joined != qn {
                add(format!("{qn}: полное имя не равно пространству имён и имени"));
            }
            let inner = t.inner.map(|i| self.get(i));
            match t.kind {
                Kind::StaticArray => match inner {
                    Some(e) if t.size as u64 == t.field_count as u64 * e.size as u64 => {}
                    _ => add(format!("{qn}: размер статического массива не равен числу элементов × размер элемента")),
                },
                Kind::Typedef => match inner {
                    Some(e) if e.size == t.size => {}
                    _ => add(format!("{qn}: размер TYPEDEF не равен размеру оригинала")),
                },
                Kind::Enum => {
                    if t.enum_values.len() != t.field_count as usize {
                        add(format!("{qn}: значений перечисления {}, fieldCount {}", t.enum_values.len(), t.field_count));
                    }
                    if inner.is_none() {
                        add(format!("{qn}: у перечисления нет базового типа"));
                    }
                }
                Kind::BlobVariant | Kind::DsVariant => {
                    if t.variant_types.first().copied() != t.inner || t.variant_types.len() != t.field_count as usize {
                        add(format!("{qn}: таблица вариантов не согласована с inner и fieldCount"));
                    }
                }
                Kind::Struct => {
                    if t.fields.len() != t.field_count as usize {
                        add(format!("{qn}: собственных полей {}, fieldCount {}", t.fields.len(), t.field_count));
                    }
                    if t.alignment == 0 || t.size % t.alignment as u32 != 0 {
                        add(format!("{qn}: размер {} не кратен выравниванию {}", t.size, t.alignment));
                    }
                    let flat = &self.flat[id.0 as usize];
                    let mut prev = 0u64;
                    for f in flat {
                        let ft = self.get(f.ty);
                        if f.offset < prev {
                            add(format!("{qn}.{}: смещение {} меньше предыдущего", f.name, f.offset));
                        }
                        prev = f.offset;
                        if f.offset + ft.size as u64 > t.size as u64 {
                            add(format!("{qn}.{}: поле выходит за размер структуры", f.name));
                        }
                        if ft.alignment != 0 && f.offset % ft.alignment as u64 != 0 {
                            add(format!("{qn}.{}: смещение {} не кратно выравниванию {}", f.name, f.offset, ft.alignment));
                        }
                    }
                    let mut names: Vec<&str> = flat.iter().map(|f| &*f.name).collect();
                    names.sort_unstable();
                    if names.windows(2).any(|w| w[0] == w[1]) {
                        add(format!("{qn}: имена полей повторяются"));
                    }
                }
                _ => {}
            }
            if t.kind.is_primitive() {
                let want = match t.kind {
                    Kind::Bool | Kind::UInt8 | Kind::SInt8 => 1,
                    Kind::UInt16 | Kind::SInt16 => 2,
                    Kind::UInt32 | Kind::SInt32 | Kind::Float32 => 4,
                    _ => 8,
                };
                if t.size != want {
                    add(format!("{qn}: размер простого типа {} вместо {want}", t.size));
                }
            }
        }
        p
    }

    /// Типы, достижимые из `roots` (поля, элементы, варианты, родители), у которых есть флаг HAS_DS
    /// или вид DS_*: в ресурсах их быть не должно.
    pub fn reachable_ds(&self, roots: &[TypeId]) -> Vec<TypeId> {
        let mut seen = vec![false; self.types.len()];
        let mut stack: Vec<TypeId> = roots.to_vec();
        let mut out = Vec::new();
        while let Some(id) = stack.pop() {
            if std::mem::replace(&mut seen[id.0 as usize], true) {
                continue;
            }
            let t = self.get(id);
            if t.flags & FLAG_HAS_DS != 0
                || matches!(t.kind, Kind::DsArray | Kind::DsString | Kind::DsOptional | Kind::DsVariant)
            {
                out.push(id);
            }
            stack.extend(t.inner);
            stack.extend(t.fields.iter().map(|f| f.ty));
            stack.extend(t.variant_types.iter().copied());
        }
        out
    }
}
