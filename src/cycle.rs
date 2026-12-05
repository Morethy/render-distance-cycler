//! The cycle logic, kept free of the game API so it can be tested on its own.

/// The preset the key moves to from `current`.
///
/// When `current` is one of `presets`, the next one in order wraps around, forward or
/// backward. When it is not, the first preset is the answer in both directions.
pub fn next_preset(current: i32, presets: &[i32], forward: bool) -> i32 {
    let Some(index) = presets.iter().position(|&p| p == current) else {
        return presets.first().copied().unwrap_or(current);
    };
    let len = presets.len();
    let next = if forward {
        (index + 1) % len
    } else {
        (index + len - 1) % len
    };
    presets[next]
}

/// Which of three tiers a value sits in, from the sorted preset list: 1, 2 or 3.
///
/// The smallest preset lights 1, the largest lights 3, and everything between is mapped by
/// rank so a custom list still lands on the three steps.
pub fn tier(value: i32, presets: &[i32]) -> i32 {
    let mut sorted = presets.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let Some(rank) = sorted.iter().position(|&p| p == value) else {
        return 0;
    };
    if sorted.len() <= 1 {
        return 1;
    }
    let span = (sorted.len() - 1) as f64;
    let step = 1.0 + 2.0 * rank as f64 / span;
    step.round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forward_wraps_through_the_default_presets() {
        let presets = [8, 2, 120];
        assert_eq!(next_preset(8, &presets, true), 2);
        assert_eq!(next_preset(2, &presets, true), 120);
        assert_eq!(next_preset(120, &presets, true), 8);
    }

    #[test]
    fn backward_wraps_the_other_way() {
        let presets = [8, 2, 120];
        assert_eq!(next_preset(8, &presets, false), 120);
        assert_eq!(next_preset(120, &presets, false), 2);
        assert_eq!(next_preset(2, &presets, false), 8);
    }

    #[test]
    fn a_value_outside_the_presets_jumps_to_the_first() {
        let presets = [8, 2, 120];
        assert_eq!(next_preset(12, &presets, true), 8);
        assert_eq!(next_preset(12, &presets, false), 8);
        assert_eq!(next_preset(0, &[4, 16], true), 4);
    }

    #[test]
    fn a_pair_cycles_in_two_steps() {
        let presets = [16, 4];
        assert_eq!(next_preset(16, &presets, true), 4);
        assert_eq!(next_preset(4, &presets, true), 16);
    }

    #[test]
    fn tiers_reach_the_three_icon_steps() {
        let presets = [8, 2, 120];
        assert_eq!(tier(2, &presets), 1);
        assert_eq!(tier(8, &presets), 2);
        assert_eq!(tier(120, &presets), 3);
    }

    #[test]
    fn tiers_map_a_longer_list_onto_three_steps() {
        let presets = [4, 8, 16, 32, 64];
        assert_eq!(tier(4, &presets), 1);
        assert_eq!(tier(64, &presets), 3);
        let middle = tier(16, &presets);
        assert!((1..=3).contains(&middle));
    }

    #[test]
    fn a_value_not_in_the_presets_has_no_tier() {
        assert_eq!(tier(12, &[8, 2, 120]), 0);
    }
}
