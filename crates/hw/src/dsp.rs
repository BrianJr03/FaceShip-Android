//! The audio DSP's host-side registers: two mailboxes, a control register, the auxiliary-RAM
//! DMA, and the audio DMA that paces sound output.
//!
//! The DSP itself is modelled at the level of the programs the game loads into it: each program
//! is a small mail protocol (see [`Program`]). This stage implements the boot ROM and the
//! startup stub; the audio mixer program is the next step.

use crate::log_at;
use sb4_runtime::Mem;
use std::collections::VecDeque;

const CSR_RESET: u16 = 1 << 0;
const CSR_HALT: u16 = 1 << 2;
const CSR_AID_INT: u16 = 1 << 3;
const CSR_AID_MASK: u16 = 1 << 4;
const CSR_ARAM_INT: u16 = 1 << 5;
const CSR_ARAM_MASK: u16 = 1 << 6;
const CSR_DSP_INT: u16 = 1 << 7;
const CSR_DSP_MASK: u16 = 1 << 8;
const CSR_INIT: u16 = 1 << 11;
const CSR_INTS: u16 = CSR_AID_INT | CSR_ARAM_INT | CSR_DSP_INT;
const CSR_MASKS: u16 = CSR_AID_MASK | CSR_ARAM_MASK | CSR_DSP_MASK;

const ARAM_SIZE: usize = 16 << 20;

/// Which program the DSP is running, as far as its mail protocol goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Program {
    /// Boot ROM: announces itself, then accepts a program upload.
    Rom,
    /// The OS's startup stub: sends one mail and stops.
    InitStub,
    /// The game's audio program, uploaded through the boot ROM.
    Audio,
}

/// Mail protocol state of the game's audio program.
///
/// The game queues a command by sending its length in mails, then that many mails (a command
/// word followed by parameters). Each command is acknowledged with an interrupting "sync" mail;
/// a mixing command is answered with "frame end" once the requested frames are done, after which
/// the game sends a "continue" mail before the next batch.
#[derive(Default)]
struct AudioProgram {
    /// Mails still expected for the command being written.
    expected: u32,
    /// The command being written: its command word, then parameters.
    writing: Vec<u32>,
    /// Complete commands waiting to run.
    commands: VecDeque<Vec<u32>>,
    /// False between "frame end" and the game's "continue" mail.
    blocked: bool,
}

const MAIL_INIT: u32 = 0xDCD1_0000;
const MAIL_SYNC: u32 = 0xDCD1_0004;
const MAIL_FRAME_END: u32 = 0xDCD1_0005;

/// A program upload in progress: the boot ROM takes (command, value) mail pairs.
#[derive(Default)]
struct Upload {
    command: Option<u32>,
    source: u32,
    length: u32,
}

pub struct Dsp {
    control: u16,
    program: Program,
    /// Mail from the DSP to the CPU: value and whether reading it raises the DSP interrupt.
    outbox: VecDeque<(u32, bool)>,
    last_mail: u32,
    upload: Upload,
    audio: AudioProgram,
    inbox_high: u16,
    regs: [u16; 0x20],
    aram: Vec<u8>,
    pub audio_dma_enabled: bool,
}

impl Dsp {
    pub fn new() -> Self {
        Dsp {
            control: CSR_HALT,
            program: Program::Rom,
            outbox: VecDeque::new(),
            last_mail: 0,
            upload: Upload::default(),
            audio: AudioProgram::default(),
            inbox_high: 0,
            regs: [0; 0x20],
            aram: Vec::new(),
            audio_dma_enabled: false,
        }
    }

    pub fn interrupt_line(&self) -> bool {
        let c = self.control;
        (c & CSR_AID_INT != 0 && c & CSR_AID_MASK != 0)
            || (c & CSR_ARAM_INT != 0 && c & CSR_ARAM_MASK != 0)
            || (c & CSR_DSP_INT != 0 && c & CSR_DSP_MASK != 0)
    }

    fn push_mail(&mut self, mail: u32, interrupt: bool) {
        if interrupt && self.outbox.is_empty() {
            self.control |= CSR_DSP_INT;
        }
        self.outbox.push_back((mail, interrupt));
    }

    fn start(&mut self, program: Program) {
        log_at!(2, "[dsp] program {program:?}");
        self.program = program;
        self.outbox.clear();
        match program {
            Program::Rom => {
                self.upload = Upload::default();
                self.push_mail(0x8071_FEED, false);
            }
            Program::InitStub => self.push_mail(0x8054_4348, false),
            // The audio program announces itself: an interrupting "initialized" mail, then a
            // handshake word.
            Program::Audio => {
                self.audio = AudioProgram::default();
                self.push_mail(MAIL_INIT, true);
                self.push_mail(0xF355_1111, false);
            }
        }
    }

    /// Audio DMA finished a buffer.
    pub fn audio_dma_done(&mut self) {
        self.control |= CSR_AID_INT;
    }

    /// Length of one audio DMA buffer in bytes.
    pub fn audio_dma_bytes(&self) -> u32 {
        (self.regs[0x36 / 2] as u32 & 0x7FFF) * 32
    }

    fn write_control(&mut self, value: u16) {
        let mut next = (self.control & CSR_INTS) | (value & !(CSR_INTS | CSR_RESET));
        // Interrupt flags are cleared by writing 1.
        next &= !(value & CSR_INTS);
        let was_init = self.control & CSR_INIT != 0;
        self.control = next;
        if value & CSR_RESET != 0 {
            self.start(Program::Rom);
        } else if was_init && value & CSR_INIT == 0 {
            self.start(Program::InitStub);
        }
        let _ = CSR_MASKS;
    }

    fn mail_from_cpu(&mut self, mail: u32) {
        log_at!(2, "[dsp] mail from game {mail:08x} ({:?})", self.program);
        match self.program {
            Program::Rom => match self.upload.command.take() {
                None => self.upload.command = Some(mail),
                Some(0x80F3_A001) => self.upload.source = mail,
                Some(0x80F3_A002) => self.upload.length = mail,
                // Entry vector: the upload is complete and the program starts.
                Some(0x80F3_D001) => {
                    log_at!(1, "[dsp] audio program loaded from {:08x}, {} bytes", self.upload.source, self.upload.length);
                    self.start(Program::Audio);
                }
                Some(_) => {}
            },
            Program::InitStub => {}
            Program::Audio => self.audio_mail(mail),
        }
    }

    fn audio_mail(&mut self, mail: u32) {
        if self.audio.expected > 0 {
            self.audio.writing.push(mail);
            self.audio.expected -= 1;
            if self.audio.expected == 0 {
                let command = std::mem::take(&mut self.audio.writing);
                self.audio.commands.push_back(command);
                self.run_audio_commands();
            }
        } else if mail & 0x8000_0000 != 0 {
            // End-of-batch control mail.
            match mail {
                0xCDD1_0001 | 0xCDD1_0003 => {
                    self.audio.blocked = false;
                    self.run_audio_commands();
                }
                0xCDD1_0002 => self.start(Program::Rom),
                _ => log_at!(1, "[dsp] audio control mail {mail:08x} not understood"),
            }
        } else if mail & 0xFFFF != 0 {
            self.audio.expected = mail & 0xFFFF;
        }
        // A mail with a zero low half is a per-voice sync during mixing; mixing here does not
        // wait for those.
    }

    fn run_audio_commands(&mut self) {
        while !self.audio.blocked {
            let Some(words) = self.audio.commands.pop_front() else { break };
            let word = words[0];
            let command = (word >> 24) & 0x7F;
            let sync = (word >> 16) & 0xFFFF;
            log_at!(2, "[dsp] audio command {command:#x} ({word:08x})");
            match command {
                // Mix: output volume, then left and right buffer addresses. Sound output comes
                // with the audio stage; for now each requested frame is reported done.
                0x02 => {
                    let frames = (word >> 16) & 0xFF;
                    for frame in 0..frames {
                        self.push_mail(MAIL_SYNC, true);
                        self.push_mail(0xF355_FF00 | frame, false);
                    }
                    self.push_mail(MAIL_FRAME_END, true);
                    self.audio.blocked = true;
                }
                // Setup, output mode and the rest: acknowledged.
                _ => {
                    self.push_mail(MAIL_SYNC, true);
                    self.push_mail(0xF355_0000 | sync, false);
                }
            }
        }
    }

    fn aram_dma(&mut self, mem: Mem) {
        let word = |regs: &[u16; 0x20], offset: usize| (regs[offset / 2] as u32) << 16 | regs[offset / 2 + 1] as u32;
        let main = word(&self.regs, 0x20);
        let aram = word(&self.regs, 0x24) as usize;
        let count = word(&self.regs, 0x28);
        let to_main = count & 0x8000_0000 != 0;
        let len = (count & 0x7FFF_FFFF) as usize;
        if self.aram.is_empty() {
            self.aram = vec![0; ARAM_SIZE];
        }
        if aram + len <= ARAM_SIZE && sb4_runtime::Mem::is_ram(main, len as u32) {
            if to_main {
                mem.write_bytes(main, &self.aram[aram..aram + len]);
            } else {
                self.aram[aram..aram + len].copy_from_slice(&mem.read_bytes(main, len as u32));
            }
        }
        self.control |= CSR_ARAM_INT;
    }

    pub fn read16(&mut self, offset: u32) -> u16 {
        match offset {
            // CPU-to-DSP mailbox: the DSP takes mail at once, so "busy" is never set.
            0x00 | 0x02 => 0,
            0x04 => self.outbox.front().map_or(0, |&(mail, _)| (mail >> 16) as u16),
            0x06 => {
                if let Some((mail, _)) = self.outbox.pop_front() {
                    self.last_mail = mail;
                    if self.outbox.front().is_some_and(|&(_, interrupt)| interrupt) {
                        self.control |= CSR_DSP_INT;
                    }
                }
                self.last_mail as u16
            }
            0x0A => self.control,
            0x3A => 0, // audio DMA blocks left
            _ => self.regs.get((offset / 2) as usize).copied().unwrap_or(0),
        }
    }

    /// Returns true if the write changed whether the audio DMA runs.
    pub fn write16(&mut self, offset: u32, value: u16, mem: Mem) -> bool {
        match offset {
            0x00 => self.inbox_high = value,
            0x02 => self.mail_from_cpu((self.inbox_high as u32) << 16 | value as u32),
            0x0A => self.write_control(value),
            _ => {
                if let Some(reg) = self.regs.get_mut((offset / 2) as usize) {
                    *reg = value;
                }
                match offset {
                    0x2A => self.aram_dma(mem),
                    0x36 => {
                        let enabled = value & 0x8000 != 0;
                        let changed = enabled != self.audio_dma_enabled;
                        self.audio_dma_enabled = enabled;
                        return changed;
                    }
                    _ => {}
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_startup_handshake() {
        let mem = Mem::new();
        let mut dsp = Dsp::new();
        // Reset: the boot ROM announces itself and the reset bit reads back clear.
        dsp.write16(0x0A, 0x08AC, mem);
        dsp.write16(0x0A, 0x08AD, mem);
        assert_eq!(dsp.read16(0x0A) & CSR_RESET, 0);
        assert_eq!(dsp.read16(0x04), 0x8071);
        assert_eq!(dsp.read16(0x06), 0xFEED);
        assert_eq!(dsp.read16(0x04), 0, "mailbox empty after reading the low half");

        // Auxiliary-RAM DMA completes at once and flags its interrupt.
        mem.write_bytes(0x8100_0000, &[1, 2, 3, 4]);
        dsp.write16(0x20, 0x0100, mem);
        dsp.write16(0x22, 0x0000, mem);
        dsp.write16(0x24, 0, mem);
        dsp.write16(0x26, 0, mem);
        dsp.write16(0x28, 0, mem);
        dsp.write16(0x2A, 4, mem);
        assert!(dsp.read16(0x0A) & CSR_ARAM_INT != 0);
        dsp.write16(0x0A, dsp.control, mem);
        assert_eq!(dsp.read16(0x0A) & CSR_ARAM_INT, 0, "acknowledged by writing it back");

        // Dropping the init bit starts the startup stub, which sends its one mail.
        let control = dsp.read16(0x0A);
        dsp.write16(0x0A, control & !CSR_INIT, mem);
        assert_eq!(dsp.read16(0x04), 0x8054);
        assert_eq!(dsp.read16(0x06), 0x4348);
    }

    #[test]
    fn program_upload_through_the_boot_rom() {
        let mem = Mem::new();
        let mut dsp = Dsp::new();
        dsp.write16(0x0A, 0x08AD, mem);
        assert_eq!((dsp.read16(0x04), dsp.read16(0x06)), (0x8071, 0xFEED));
        let mut send = |mail: u32| {
            dsp.write16(0x00, (mail >> 16) as u16, mem);
            dsp.write16(0x02, mail as u16, mem);
            assert_eq!(dsp.read16(0x00) & 0x8000, 0, "mail is taken at once");
        };
        for mail in [0x80F3_A001, 0x8012_3400, 0x80F3_C002, 0, 0x80F3_A002, 0x1F00, 0x80F3_B002, 0, 0x80F3_D001, 0x10] {
            send(mail);
        }
        assert_eq!(dsp.program, Program::Audio);
        assert_eq!((dsp.upload.source, dsp.upload.length), (0x8012_3400, 0x1F00));
        // "Initialized" raises the DSP interrupt; the handshake word follows.
        assert!(dsp.read16(0x0A) & CSR_DSP_INT != 0);
        assert_eq!((dsp.read16(0x04), dsp.read16(0x06)), (0xDCD1, 0x0000));
        assert_eq!((dsp.read16(0x04), dsp.read16(0x06)), (0xF355, 0x1111));

        // A two-mail command is acknowledged with a sync mail carrying its sync word.
        let mut send = |mail: u32| {
            dsp.write16(0x00, (mail >> 16) as u16, mem);
            dsp.write16(0x02, mail as u16, mem);
        };
        send(2);
        send(0x8E12_0000);
        send(0x1234_5678);
        assert_eq!((dsp.read16(0x04), dsp.read16(0x06)), (0xDCD1, 0x0004));
        assert_eq!((dsp.read16(0x04), dsp.read16(0x06)), (0xF355, 0x8E12));
        assert_eq!(dsp.read16(0x04), 0);
    }
}
