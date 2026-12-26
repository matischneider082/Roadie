//! MIDI bytes to messages, and the little state machine behind registered parameters (RPN).

/// A channel message. Channels are 0-based here; only public types use 1..=16.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Message {
    NoteOn {
        channel: u8,
        key: u8,
        vel: u8,
    },
    NoteOff {
        channel: u8,
        key: u8,
    },
    Control {
        channel: u8,
        number: u8,
        value: u8,
    },
    Program {
        channel: u8,
        number: u8,
    },
    Pressure {
        channel: u8,
        value: u8,
    },
    PolyPressure {
        channel: u8,
        key: u8,
        value: u8,
    },
    /// -8192..=8191, 0 being straight.
    Bend {
        channel: u8,
        raw: i16,
    },
}

/// Parse one complete message. Clock, sysex and malformed messages give `None`.
pub(crate) fn parse(bytes: &[u8]) -> Option<Message> {
    // Validate each required data byte before using it as a key, pressure or controller value.
    let (&status, data) = bytes.split_first()?;
    let channel = status & 0x0F;
    let byte = |i: usize| data.get(i).copied().filter(|b| *b < 0x80);
    let first = byte(0)?;
    Some(match status & 0xF0 {
        0x80 => {
            byte(1)?;
            Message::NoteOff {
                channel,
                key: first,
            }
        }
        0x90 => match byte(1)? {
            0 => Message::NoteOff {
                channel,
                key: first,
            },
            vel => Message::NoteOn {
                channel,
                key: first,
                vel,
            },
        },
        0xA0 => Message::PolyPressure {
            channel,
            key: first,
            value: byte(1)?,
        },
        0xB0 => Message::Control {
            channel,
            number: first,
            value: byte(1)?,
        },
        0xC0 => Message::Program {
            channel,
            number: first,
        },
        0xD0 => Message::Pressure {
            channel,
            value: first,
        },
        0xE0 => {
            let wide = i16::from(first) | (i16::from(byte(1)?) << 7);
            Message::Bend {
                channel,
                raw: wide - 8192,
            }
        }
        _ => return None,
    })
}

/// What a controller message meant to the registered-parameter machinery.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Param {
    /// Not part of a parameter message: an ordinary controller.
    Ordinary,
    /// Part of one, with nothing to do yet.
    Consumed,
    /// RPN 0: bend range in semitones.
    BendRange(f32),
    /// RPN 6: MPE configuration, the number of member channels.
    MpeMembers(u8),
}

/// Parameter numbers are sent in pieces; this remembers the pieces for one channel.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ParamState {
    msb: u8,
    lsb: u8,
    /// False while a non-registered parameter (NRPN) is selected.
    registered: bool,
    whole_semis: u8,
}

impl ParamState {
    const NONE: u8 = 127;

    pub const fn new() -> Self {
        Self {
            msb: Self::NONE,
            lsb: Self::NONE,
            registered: true,
            whole_semis: 2,
        }
    }

    pub fn control(&mut self, number: u8, value: u8) -> Param {
        match number {
            98 | 99 => self.registered = false,
            100 => (self.registered, self.lsb) = (true, value),
            101 => (self.registered, self.msb) = (true, value),
            6 | 38 | 96 | 97 => return self.data(number, value),
            _ => return Param::Ordinary,
        }
        Param::Consumed
    }

    fn data(&mut self, number: u8, value: u8) -> Param {
        if !self.registered {
            return Param::Consumed;
        }
        match (self.msb, self.lsb, number) {
            (0, 0, 6) => {
                self.whole_semis = value.min(96);
                Param::BendRange(f32::from(self.whole_semis))
            }
            (0, 0, 38) => {
                Param::BendRange(f32::from(self.whole_semis) + f32::from(value.min(99)) / 100.0)
            }
            (0, 6, 6) => Param::MpeMembers(value),
            // Nothing is selected, so this is somebody's knob that happens to send CC6.
            (Self::NONE, Self::NONE, _) => Param::Ordinary,
            _ => Param::Consumed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_channel_messages() {
        assert_eq!(
            parse(&[0x92, 50, 90]),
            Some(Message::NoteOn {
                channel: 2,
                key: 50,
                vel: 90
            })
        );
        assert_eq!(
            parse(&[0x92, 50, 0]),
            Some(Message::NoteOff {
                channel: 2,
                key: 50
            })
        );
        assert_eq!(
            parse(&[0xE1, 0, 64]),
            Some(Message::Bend { channel: 1, raw: 0 })
        );
        assert_eq!(
            parse(&[0xE1, 127, 127]),
            Some(Message::Bend {
                channel: 1,
                raw: 8191
            })
        );
        assert_eq!(
            parse(&[0xE1, 0, 0]),
            Some(Message::Bend {
                channel: 1,
                raw: -8192
            })
        );
        assert_eq!(
            parse(&[0xD6, 33]),
            Some(Message::Pressure {
                channel: 6,
                value: 33
            })
        );
    }

    // Check the channel nibble and the full key and pressure ranges independently.
    #[test]
    fn reads_poly_pressure() {
        assert_eq!(
            parse(&[0xAF, 127, 0]),
            Some(Message::PolyPressure {
                channel: 15,
                key: 127,
                value: 0
            })
        );
    }

    // Reject truncated messages and status bytes where data should be.
    #[test]
    fn ignores_what_is_not_a_whole_channel_message() {
        // Include malformed aftertouch so neither field can bypass validation.
        let junk: [&[u8]; 11] = [
            &[],
            &[0x90],
            &[0x90, 60],
            &[60, 60, 60],
            &[0x90, 200, 90],
            &[0xF8],
            &[0xF0, 1, 2, 0xF7],
            &[0xE0, 1],
            &[0xA0, 60],
            &[0xA0, 128, 10],
            &[0xA0, 60, 128],
        ];
        for bytes in junk {
            assert_eq!(parse(bytes), None, "{bytes:?}");
        }
    }

    #[test]
    fn registered_parameters() {
        let mut p = ParamState::new();
        assert_eq!(p.control(6, 10), Param::Ordinary);
        assert_eq!(p.control(101, 0), Param::Consumed);
        assert_eq!(p.control(100, 0), Param::Consumed);
        assert_eq!(p.control(6, 12), Param::BendRange(12.0));
        assert_eq!(p.control(38, 50), Param::BendRange(12.5));
        p.control(100, 6);
        assert_eq!(p.control(6, 6), Param::MpeMembers(6));
        p.control(99, 0);
        p.control(98, 0);
        assert_eq!(
            p.control(6, 12),
            Param::Consumed,
            "NRPN 0 is not the bend range"
        );
        assert_eq!(p.control(74, 1), Param::Ordinary);
    }
}
