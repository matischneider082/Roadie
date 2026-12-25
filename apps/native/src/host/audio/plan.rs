//! What to ask of a sound device where the system leaves the choice to us: the rate, and how many frames to
//! hand over at a time. Fewer frames are heard sooner, but leave less time to make them.

use super::NATIVE_RATES;

/// Frames to choose from, at 44.1 and 48 kHz. Twice as many last as long at 96 kHz.
const SIZES: [u32; 7] = [32, 64, 128, 256, 512, 1024, 2048];
const USUAL: usize = 2;
const FAST: usize = 0;

/// A rate for the device and one for the engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rates {
    pub device: u32,
    /// The engine makes this many frames for each one of the device.
    pub squeeze: u32,
}

impl Rates {
    pub fn engine(self) -> u32 {
        self.device * self.squeeze
    }

    /// `now` is what the device runs at, `ranges` what it can do, and `engine` the rate of the engine there is.
    ///
    /// A device that can do any rate gets the engine's, so that the song carries on. Otherwise it keeps its
    /// own, because other programs would hear a change. Telephone-quality headsets get every second or third
    /// frame.
    pub fn choose(now: u32, ranges: &[(u32, u32)], engine: Option<u32>) -> Option<Self> {
        const GOOD: [u32; 4] = [48_000, 44_100, 96_000, 88_200];
        let as_is = |device| Self { device, squeeze: 1 };
        let can = |rate: u32| {
            ranges
                .iter()
                .any(|(low, high)| (*low..=*high).contains(&rate))
        };
        let flexible = |rate: &u32| {
            let around = |(low, high): &(u32, u32)| low < high && (*low..=*high).contains(rate);
            ranges.iter().any(around)
        };
        if let Some(rate) = engine.filter(|r| NATIVE_RATES.contains(r)).filter(flexible) {
            return Some(as_is(rate));
        }
        if NATIVE_RATES.contains(&now) {
            return Some(as_is(now));
        }
        if let Some(rate) = GOOD.into_iter().find(|r| can(*r)) {
            return Some(as_is(rate));
        }
        let low = *NATIVE_RATES.start();
        (4_000..low).contains(&now).then(|| Self {
            device: now,
            squeeze: low.div_ceil(now),
        })
    }
}

/// What happened when the sound ran out again and again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grown {
    /// Open the device once more, with larger portions.
    Larger,
    /// Fast response would be no faster than usual.
    AsSlowAsUsual,
    /// Nothing more can be done.
    No,
}

/// How many frames to hand over at a time. Starts with what normally works, and takes more on a computer that
/// cannot keep up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Portions {
    usual: usize,
    fast: usize,
}

impl Default for Portions {
    fn default() -> Self {
        Self {
            usual: USUAL,
            fast: FAST,
        }
    }
}

impl Portions {
    /// `range` is what the device takes.
    pub fn frames(self, fast: bool, rate: u32, range: (u32, u32)) -> u32 {
        let size = SIZES[if fast { self.fast } else { self.usual }];
        let size = if rate > 64_000 { size * 2 } else { size };
        size.clamp(range.0.max(1), range.1.max(range.0).max(1))
    }

    /// Whether this device would take noticeably smaller portions than usual.
    pub fn can_be_fast(self, rate: u32, range: (u32, u32)) -> bool {
        self.frames(true, rate, range) * 2 <= self.frames(false, rate, range)
    }

    /// The sound keeps running out.
    pub fn grow(&mut self, fast: bool) -> Grown {
        if fast {
            self.fast += 1;
            if self.fast < self.usual {
                Grown::Larger
            } else {
                self.fast = FAST;
                Grown::AsSlowAsUsual
            }
        } else if self.usual + 1 < SIZES.len() {
            self.usual += 1;
            Grown::Larger
        } else {
            Grown::No
        }
    }

    /// Move on to a portion that is genuinely larger than `current` on this device.
    pub fn grow_past(
        &mut self,
        fast: bool,
        rate: u32,
        range: Option<(u32, u32)>,
        current: u32,
    ) -> Grown {
        let Some(range) = range else {
            // Without a buffer range the device always gets its default size.
            return if fast {
                self.fast = FAST;
                Grown::AsSlowAsUsual
            } else {
                Grown::No
            };
        };
        let mut next = *self;
        let usual = next.frames(false, rate, range);
        loop {
            match next.grow(fast) {
                Grown::Larger => {
                    let frames = next.frames(fast, rate, range);
                    if fast && frames >= usual {
                        self.fast = FAST;
                        return Grown::AsSlowAsUsual;
                    }
                    if frames > current {
                        *self = next;
                        return Grown::Larger;
                    }
                }
                Grown::AsSlowAsUsual => {
                    *self = next;
                    return Grown::AsSlowAsUsual;
                }
                Grown::No => return Grown::No,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANY: (u32, u32) = (16, 4096);

    #[test]
    fn a_device_keeps_its_own_rate_unless_it_does_not_mind() {
        let fixed = [(44_100, 44_100), (48_000, 48_000), (192_000, 192_000)];
        let choose = |now, ranges: &[_], engine| {
            Rates::choose(now, ranges, engine).map(|r| (r.device, r.squeeze))
        };
        assert_eq!(choose(44_100, &fixed, None), Some((44_100, 1)));
        assert_eq!(
            choose(44_100, &fixed, Some(48_000)),
            Some((44_100, 1)),
            "others are listening too"
        );
        assert_eq!(
            choose(48_000, &[(4_000, 192_000)], Some(44_100)),
            Some((44_100, 1)),
            "the song carries on"
        );
        assert_eq!(choose(192_000, &fixed, Some(96_000)), Some((48_000, 1)));
        assert_eq!(choose(192_000, &[(192_000, 192_000)], None), None);
    }

    #[test]
    fn a_headset_in_telephone_quality_still_plays() {
        for (now, squeeze) in [(8_000, 6), (16_000, 3), (24_000, 2), (22_050, 2)] {
            let rates = Rates::choose(now, &[(now, now)], Some(48_000)).unwrap();
            assert_eq!((rates.device, rates.squeeze), (now, squeeze));
            assert!(NATIVE_RATES.contains(&rates.engine()), "{rates:?}");
        }
    }

    #[test]
    fn fast_response_means_smaller_portions() {
        let p = Portions::default();
        assert_eq!(
            (p.frames(true, 48_000, ANY), p.frames(false, 48_000, ANY)),
            (32, 128)
        );
        assert_eq!(p.frames(false, 96_000, ANY), 256, "just as long");
        assert_eq!(p.frames(true, 48_000, (64, 4096)), 64);
        assert!(p.can_be_fast(48_000, ANY));
        assert!(!p.can_be_fast(48_000, (512, 4096)), "it takes 512 at least");
        assert!(!p.can_be_fast(48_000, (160, 4096)), "hardly any faster");
        assert_eq!(p.frames(true, 48_000, (0, 0)), 1, "nonsense does no harm");
    }

    #[test]
    fn portions_grow_until_it_makes_no_sense_any_more() {
        let mut p = Portions::default();
        assert_eq!(p.grow(true), Grown::Larger);
        assert_eq!(p.frames(true, 48_000, ANY), 64);
        assert_eq!(p.grow(true), Grown::AsSlowAsUsual);
        for size in [256, 512, 1024, 2048] {
            assert_eq!(p.grow(false), Grown::Larger);
            assert_eq!(p.frames(false, 48_000, ANY), size);
        }
        assert_eq!(p.grow(false), Grown::No);
    }

    #[test]
    fn clamped_portions_skip_unchanged_sizes() {
        // When the device clamps 32 up to 64, fast mode has no room below the 128 usual size.
        let mut clamped = Portions::default();
        assert_eq!(
            clamped.grow_past(true, 48_000, Some((64, 4096)), 64),
            Grown::AsSlowAsUsual
        );

        // When the minimum is already 512, usual mode jumps straight to 1024 in one reopen.
        let mut high_min = Portions::default();
        assert_eq!(
            high_min.grow_past(false, 48_000, Some((512, 4096)), 512),
            Grown::Larger
        );
        assert_eq!(high_min.frames(false, 48_000, (512, 4096)), 1024);

        // Already at the device maximum or using an unknown range: never trigger a pointless reopen.
        let mut capped = Portions::default();
        let before = capped;
        assert_eq!(
            capped.grow_past(false, 48_000, Some((16, 128)), 128),
            Grown::No
        );
        assert_eq!(capped, before);
        assert_eq!(capped.grow_past(false, 48_000, None, 128), Grown::No);
        assert_eq!(
            capped.grow_past(true, 48_000, Some((16, 64)), 32),
            Grown::AsSlowAsUsual
        );

        // At 96 kHz portions are doubled: 64 -> 128 -> AsSlowAsUsual (usual is 256).
        let mut fast_96 = Portions::default();
        assert_eq!(
            fast_96.grow_past(true, 96_000, Some((32, 4096)), 64),
            Grown::Larger
        );
        assert_eq!(fast_96.frames(true, 96_000, (32, 4096)), 128);
        assert_eq!(
            fast_96.grow_past(true, 96_000, Some((32, 4096)), 128),
            Grown::AsSlowAsUsual
        );
    }
}
