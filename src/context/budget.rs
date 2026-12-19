//! Derives context sizing (prompt tokens, files per step, characters per file)
//! from the model context window.
//!
//! The curve is anchored on three tiers and interpolated linearly in between:
//!
//! | Window  | Prompt tokens | Files/step | Chars/file |
//! |---------|--------------:|-----------:|-----------:|
//! | 65,536  | 16,000        | 3          | 8,000      |
//! | 131,072 | 32,000        | 6          | 16,000     |
//! | 262,144 | 65,000        | 10         | 32,000     |
//!
//! Windows beyond the outer tiers are clamped (above) or scaled down
//! proportionally with sane floors (below). The values are starting points to be
//! validated with measurements, not constants of nature.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContextBudget {
    pub max_prompt_tokens: usize,
    pub max_files_per_step: usize,
    pub max_chars_per_file: usize,
}

const TIERS: [(usize, usize, usize, usize); 3] = [
    (65_536, 16_000, 3, 8_000),
    (131_072, 32_000, 6, 16_000),
    (262_144, 65_000, 10, 32_000),
];

fn lerp(x: usize, x0: usize, x1: usize, y0: usize, y1: usize) -> usize {
    if x1 <= x0 {
        return y0;
    }
    let num = (y1 as i128 - y0 as i128) * (x as i128 - x0 as i128);
    (y0 as i128 + num / (x1 as i128 - x0 as i128)) as usize
}

impl ContextBudget {
    pub fn for_window(window: usize) -> Self {
        let first = TIERS[0];
        let last = TIERS[TIERS.len() - 1];

        if window >= last.0 {
            return Self {
                max_prompt_tokens: last.1,
                max_files_per_step: last.2,
                max_chars_per_file: last.3,
            };
        }

        if window <= first.0 {
            let ratio = window as f64 / first.0 as f64;
            return Self {
                max_prompt_tokens: ((first.1 as f64 * ratio) as usize).max(4_000),
                max_files_per_step: if ratio >= 0.5 { first.2 } else { 2 },
                max_chars_per_file: ((first.3 as f64 * ratio) as usize).max(4_000),
            };
        }

        for pair in TIERS.windows(2) {
            let (lo, hi) = (pair[0], pair[1]);
            if window <= hi.0 {
                return Self {
                    max_prompt_tokens: lerp(window, lo.0, hi.0, lo.1, hi.1),
                    max_files_per_step: lerp(window, lo.0, hi.0, lo.2, hi.2),
                    max_chars_per_file: lerp(window, lo.0, hi.0, lo.3, hi.3),
                };
            }
        }

        Self {
            max_prompt_tokens: last.1,
            max_files_per_step: last.2,
            max_chars_per_file: last.3,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_anchor_tiers_exactly() {
        assert_eq!(
            ContextBudget::for_window(65_536),
            ContextBudget {
                max_prompt_tokens: 16_000,
                max_files_per_step: 3,
                max_chars_per_file: 8_000
            }
        );
        assert_eq!(
            ContextBudget::for_window(131_072),
            ContextBudget {
                max_prompt_tokens: 32_000,
                max_files_per_step: 6,
                max_chars_per_file: 16_000
            }
        );
        assert_eq!(
            ContextBudget::for_window(262_144),
            ContextBudget {
                max_prompt_tokens: 65_000,
                max_files_per_step: 10,
                max_chars_per_file: 32_000
            }
        );
    }

    #[test]
    fn interpolates_between_tiers_and_clamps_outside() {
        let mid = ContextBudget::for_window(196_608);
        assert_eq!(mid.max_prompt_tokens, 48_500);
        assert_eq!(mid.max_files_per_step, 8);
        assert_eq!(mid.max_chars_per_file, 24_000);

        let huge = ContextBudget::for_window(1_000_000);
        assert_eq!(huge, ContextBudget::for_window(262_144));
    }

    #[test]
    fn scales_down_small_windows_with_floors() {
        let small = ContextBudget::for_window(32_768);
        assert_eq!(small.max_prompt_tokens, 8_000);
        assert_eq!(small.max_files_per_step, 3);
        assert_eq!(small.max_chars_per_file, 4_000);

        let tiny = ContextBudget::for_window(8_192);
        assert_eq!(tiny.max_prompt_tokens, 4_000);
        assert_eq!(tiny.max_files_per_step, 2);
        assert_eq!(tiny.max_chars_per_file, 4_000);

        let zero = ContextBudget::for_window(0);
        assert_eq!(zero.max_prompt_tokens, 4_000);
    }

    #[test]
    fn grows_monotonically_with_the_window() {
        let mut prev = ContextBudget::for_window(8_192);
        for w in (16_384..=300_000).step_by(8_192) {
            let cur = ContextBudget::for_window(w);
            assert!(cur.max_prompt_tokens >= prev.max_prompt_tokens);
            assert!(cur.max_files_per_step >= prev.max_files_per_step);
            assert!(cur.max_chars_per_file >= prev.max_chars_per_file);
            prev = cur;
        }
    }
}
