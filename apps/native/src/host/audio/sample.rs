//! The kinds of samples Windows drivers take.
//!
//! In shared mode Windows takes floats. A driver that is opened directly usually wants whole
//! numbers, so [`Sample`] lists the kinds worth trying, best first.

use crate::host::format::interleave;
use windows::{core::GUID, Win32::Media::Audio::*};

const EXTENSIBLE: u16 = 0xFFFE;
const PCM: u16 = 1;
const FLOAT: u16 = 3;
const FRONT_CENTER: u32 = 4;
const FRONT_LEFT_AND_RIGHT: u32 = 3;

/// How one sample is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sample {
    /// 24 bits at the top of a 32-bit number.
    Int24In32,
    Int32,
    Int16,
    Float,
}

impl Sample {
    /// Best first.
    pub const ALL: [Self; 4] = [Self::Int24In32, Self::Int32, Self::Int16, Self::Float];

    /// Bytes in memory, and the bits of them that count.
    fn size(self) -> (u16, u16) {
        match self {
            Self::Int24In32 => (4, 24),
            Self::Int32 | Self::Float => (4, 32),
            Self::Int16 => (2, 16),
        }
    }

    /// The description Windows wants of a stream like this.
    pub fn describe(self, rate: u32, channels: u16) -> WAVEFORMATEXTENSIBLE {
        let (bytes, valid) = self.size();
        let tag = if self == Self::Float { FLOAT } else { PCM };
        let block = bytes * channels;
        WAVEFORMATEXTENSIBLE {
            Format: WAVEFORMATEX {
                wFormatTag: EXTENSIBLE,
                nChannels: channels,
                nSamplesPerSec: rate,
                nAvgBytesPerSec: rate * block as u32,
                nBlockAlign: block,
                wBitsPerSample: bytes * 8,
                cbSize: 22,
            },
            Samples: WAVEFORMATEXTENSIBLE_0 {
                wValidBitsPerSample: valid,
            },
            dwChannelMask: match channels {
                1 => FRONT_CENTER,
                2 => FRONT_LEFT_AND_RIGHT,
                // Let the driver decide which speaker is which; the first two get the music.
                _ => 0,
            },
            SubFormat: GUID::from_u128(
                0x00000000_0000_0010_8000_00aa00389b71 | (tag as u128) << 96,
            ),
        }
    }

    /// Write both channels to a buffer that Windows lent us.
    ///
    /// # Safety
    /// `out` must be valid for writing `left.len()` frames of `channels` samples of this kind.
    pub unsafe fn write(self, left: &[f32], right: &[f32], out: *mut u8, channels: usize) {
        let samples = left.len() * channels;
        match self {
            Self::Float => {
                let out = std::slice::from_raw_parts_mut(out as *mut f32, samples);
                interleave(left, right, out, channels, |v| v);
            }
            Self::Int16 => {
                let out = std::slice::from_raw_parts_mut(out as *mut i16, samples);
                interleave(left, right, out, channels, |v| {
                    (v * 32_767.0).round() as i16
                });
            }
            Self::Int24In32 => {
                let out = std::slice::from_raw_parts_mut(out as *mut i32, samples);
                interleave(left, right, out, channels, |v| {
                    ((v * 8_388_607.0).round() as i32) << 8
                });
            }
            Self::Int32 => {
                let out = std::slice::from_raw_parts_mut(out as *mut i32, samples);
                // Converting back to an integer saturates, so full scale cannot wrap round.
                interleave(left, right, out, channels, |v| (v * 2_147_483_648.0) as i32);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two frames through `write`, read back as raw numbers of type `T`.
    fn written<T: Copy + Default>(
        kind: Sample,
        l: [f32; 2],
        r: [f32; 2],
        channels: usize,
    ) -> Vec<T> {
        let mut out = vec![T::default(); 2 * channels];
        // SAFETY: room for two frames of `T`, which the caller matches to `kind`.
        unsafe { kind.write(&l, &r, out.as_mut_ptr() as *mut u8, channels) };
        out
    }

    #[test]
    fn fits_any_number_of_channels() {
        let (l, r) = ([0.5, 1.0], [0.1, -1.0]);
        assert_eq!(written::<f32>(Sample::Float, l, r, 1), [0.3, 0.0]);
        assert_eq!(
            written::<f32>(Sample::Float, l, r, 6),
            [0.5, 0.1, 0.0, 0.0, 0.0, 0.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0]
        );
    }

    #[test]
    fn full_scale_never_wraps_round() {
        let (l, r) = ([1.0, 5.0], [-1.0, -5.0]);
        let (top, bottom) = (8_388_607 << 8, -8_388_607 << 8);
        assert_eq!(
            written::<i32>(Sample::Int24In32, l, r, 2),
            [top, bottom, top, bottom]
        );
        assert_eq!(
            written::<i32>(Sample::Int32, l, r, 2),
            [i32::MAX, i32::MIN, i32::MAX, i32::MIN]
        );
        assert_eq!(
            written::<i16>(Sample::Int16, l, r, 2),
            [32_767, -32_767, 32_767, -32_767]
        );
    }

    #[test]
    fn bad_samples_never_reach_the_speakers() {
        for kind in [Sample::Int24In32, Sample::Int32] {
            let out = written::<i32>(kind, [f32::NAN, 0.0], [f32::INFINITY, 0.0], 2);
            assert_eq!(out, [0; 4]);
        }
        assert_eq!(
            written::<f32>(Sample::Float, [f32::NAN, 7.0], [-9.0, 0.2], 2),
            [0.0, -1.0, 1.0, 0.2]
        );
    }

    #[test]
    fn descriptions_add_up() {
        for kind in Sample::ALL {
            let d = kind.describe(48_000, 2);
            let f = d.Format;
            assert_eq!({ f.nBlockAlign }, 2 * f.wBitsPerSample / 8);
            assert_eq!({ f.nAvgBytesPerSec }, 48_000 * f.nBlockAlign as u32);
            let sub = d.SubFormat;
            assert_eq!(sub.data1, if kind == Sample::Float { 3 } else { 1 });
            assert_eq!((sub.data2, sub.data3), (0, 0x10));
        }
    }
}
