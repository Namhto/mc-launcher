//! The colour of the picture of an instance. It means nothing, and helps to tell instances apart.

use serde::{Deserialize, Deserializer, Serialize};
use specta::Type;

/// In the order in which new instances get them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Colour {
    Violet,
    Green,
    Blue,
    Yellow,
    Copper,
    Red,
    Grey,
}

use Colour::{Blue, Copper, Green, Grey, Red, Violet, Yellow};

const ALL: [Colour; 7] = [Violet, Green, Blue, Yellow, Copper, Red, Grey];

impl Colour {
    /// The one of an instance from before a colour was kept. It goes with the name of the folder.
    pub fn of_folder(id: &str) -> Self {
        // The order of those launchers. With another one the pictures would change.
        const BEFORE: [Colour; 7] = [Violet, Grey, Copper, Blue, Yellow, Green, Red];
        let sum = id.chars().fold(0, |sum, sign| {
            (sum * 31 + u64::from(u32::from(sign))) % 1_000_003
        });
        BEFORE[(sum % 7) as usize]
    }

    /// The one that the fewest have, and of several the first.
    pub fn least_used(used: &[Self]) -> Self {
        let times = |colour: &Self| used.iter().filter(|one| *one == colour).count();
        ALL.into_iter().min_by_key(times).unwrap_or(Violet)
    }
}

/// One that this launcher does not know is none. A picture is no reason to refuse an instance.
pub(super) fn or_none<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Colour>, D::Error> {
    let kept = serde_json::Value::deserialize(from)?;
    Ok(Colour::deserialize(kept).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_instance_from_before_keeps_its_colour() {
        // As the last launcher without kept colours showed them.
        for (id, colour) in [("survival", Green), ("pvp", Yellow), ("été", Yellow)] {
            assert_eq!(Colour::of_folder(id), colour, "{id}");
        }
    }

    #[test]
    fn a_new_one_gets_the_colour_that_the_fewest_have() {
        assert_eq!(Colour::least_used(&[]), Violet);
        assert_eq!(Colour::least_used(&[Violet]), Green);
        assert_eq!(Colour::least_used(&[Green, Violet, Green]), Blue);
        let mut twice = ALL.repeat(2);
        assert_eq!(Colour::least_used(&twice), Violet);
        // One of the yellow ones was deleted.
        twice.remove(3);
        assert_eq!(Colour::least_used(&twice), Yellow);
    }
}
