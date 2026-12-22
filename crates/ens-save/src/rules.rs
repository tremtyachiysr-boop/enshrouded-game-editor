//! Проверки правок, которым нужны данные игры, а не только формат файла (сейчас — краски).
//!
//! Без данных игры ([`NO_RULES`], `Rules::default()`) новую краску проверить нельзя — она не пишется;
//! краска, которая уже лежала в исходном файле у того же предмета, остаётся как была.

use std::collections::HashSet;

/// Данные игры для проверок правок.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    /// Краски игры: id предметов категории `ColorPalette` (их же даёт выбрать интерфейс).
    /// `None` — список красок не загружен.
    paints: Option<HashSet<u32>>,
}

/// Без данных игры: новые краски не пишутся.
pub static NO_RULES: Rules = Rules { paints: None };

/// Код отказа «краски нет среди красок игры».
pub const BAD_PAINT: &str = "bad-paint";

impl Rules {
    /// Правила с этим списком красок игры.
    pub fn with_paints(ids: impl IntoIterator<Item = u32>) -> Rules {
        Rules { paints: Some(ids.into_iter().collect()) }
    }

    /// Краска `id` есть среди красок игры.
    pub fn is_paint(&self, id: u32) -> bool {
        self.paints.as_ref().is_some_and(|p| p.contains(&id))
    }

    /// Новая или изменённая краска: только из красок игры. Отказ — код [`BAD_PAINT`] с подробностями.
    pub fn check_paint(&self, id: u32) -> Result<(), String> {
        match &self.paints {
            None => Err(format!("{BAD_PAINT}|краску {id} проверить нельзя: список красок игры не загружен")),
            Some(p) if !p.contains(&id) => Err(format!("{BAD_PAINT}|краски {id} нет среди красок игры")),
            Some(_) => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paints_checked_against_game_list() {
        let r = Rules::with_paints([7, 9]);
        assert!(r.check_paint(7).is_ok());
        assert!(r.check_paint(8).unwrap_err().starts_with("bad-paint|"));
        assert!(NO_RULES.check_paint(7).unwrap_err().starts_with("bad-paint|"));
        assert!(!NO_RULES.is_paint(7) && r.is_paint(9));
    }
}
