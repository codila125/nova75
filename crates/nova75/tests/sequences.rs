//! Full command sequences against a fake keyboard, through the public API.

use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

use nova75::{
    Action, Device, DeviceInfo, Effect, EffectConfig, Error, Fit, Frames, Layer, Level, Nova75, Packet,
    Result, Rgb, Settings, State, Step, Transport, layout, perkey, state::Lighting,
};

/// Records everything sent; replies echo the command with an ACK (or without, if `ack` is false).
/// After a read command's ACK, further replies come from `data` until the next send.
#[derive(Default)]
struct Fake {
    sent: Vec<Packet>,
    pages: Vec<Vec<u8>>,
    ack: bool,
    data: VecDeque<Packet>,
    reading: bool,
    read_reply: ReadReply,
}

/// How the fake answers a read command.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum ReadReply {
    /// An ACK, then the data.
    #[default]
    Ack,
    /// The first data packet straight away, as the firmware sometimes does.
    DataFirst,
    /// A refusal (reply byte 3 = `FF`).
    Refuse,
}

const READ_OPS: [u8; 6] = [0x05, 0x10, 0x12, 0x14, 0x16, 0x22];

impl Fake {
    fn new() -> Self {
        Self { ack: true, ..Self::default() }
    }

    /// The first two bytes of each sent packet, as hex.
    fn heads(&self) -> Vec<String> {
        self.sent.iter().map(|p| format!("{:02x}{:02x}", p[0], p[1])).collect()
    }
}

impl Transport for Fake {
    fn send_feature(&mut self, report: &Packet) -> Result<()> {
        self.sent.push(*report);
        self.reading = false;
        Ok(())
    }

    fn get_feature(&mut self) -> Result<Packet> {
        if self.reading {
            return self
                .data
                .pop_front()
                .ok_or_else(|| Error::Transfer("read more packets than scripted".into()));
        }
        let mut reply = *self.sent.last().unwrap_or(&[0; 64]);
        reply[3] = u8::from(self.ack);
        let is_read = reply[0] == 0x04 && READ_OPS.contains(&reply[1]);
        if !is_read {
            return Ok(reply);
        }
        match self.read_reply {
            ReadReply::Refuse => {
                reply[3] = 0xFF;
                Ok(reply)
            }
            ReadReply::Ack => {
                self.reading = true;
                Ok(reply)
            }
            ReadReply::DataFirst => {
                self.reading = true;
                self.get_feature()
            }
        }
    }

    fn write_lcd(&mut self, page: &[u8]) -> Result<()> {
        self.pages.push(page.to_vec());
        Ok(())
    }

    fn read_lcd_ack(&mut self, _timeout: Duration) -> Result<bool> {
        Ok(true)
    }
}

fn keyboard(fake: &mut Fake) -> Nova75<&mut Fake> {
    Nova75::new(Device::new(fake).with_delay(Duration::ZERO), State::in_memory())
}

#[test]
fn effect() {
    let mut fake = Fake::new();
    let cfg = EffectConfig { effect: Effect::Ripples, color: Rgb::new(0, 170, 255), ..Default::default() };
    keyboard(&mut fake).set_effect(&cfg).unwrap();
    assert_eq!(fake.heads(), ["0418", "0413", "0f00", "0402", "04f0"]);
    assert_eq!(fake.sent[1][8], 0x01);
}

#[test]
fn per_key_switches_mode_then_sends_table() {
    let mut fake = Fake::new();
    keyboard(&mut fake)
        .set_key_colors([("w", Rgb::new(255, 0, 0))], Some(Rgb::new(0, 0, 40)), Level::MAX)
        .unwrap();
    let heads = fake.heads();
    assert_eq!(&heads[..5], ["0418", "0413", "8000", "0402", "04f0"]);
    assert_eq!(&heads[5..7], ["0418", "0423"]);
    assert_eq!(heads.len(), 7 + 9 + 2);
    assert_eq!(&heads[heads.len() - 2..], ["0402", "04f0"]);
}

#[test]
fn remap_fn_layer() {
    let mut fake = Fake::new();
    let mut kb = keyboard(&mut fake);
    kb.remap(Layer::Fn, [("k", "z".parse::<Action>().unwrap())]).unwrap();
    let recorded = kb.state().snapshot().remap_fn.as_ref().unwrap().value.clone();
    assert_eq!(recorded.get("k").map(String::as_str), Some("z"));
    assert_eq!(&fake.heads()[..2], ["0418", "0427"]);
    assert_eq!(fake.sent.len(), 2 + 9 + 2);
}

#[test]
fn macros_have_no_begin() {
    let mut fake = Fake::new();
    let packets = keyboard(&mut fake).set_macros(&[vec!["text:hi".parse::<Step>().unwrap()]]).unwrap();
    assert_eq!(packets, 7);
    assert_eq!(&fake.heads()[..2], ["0419", "0415"]);
    assert_eq!(fake.sent[1][8], 7);
    assert_eq!(fake.heads().last().map(String::as_str), Some("0402"));
}

#[test]
fn settings_and_clock() {
    let mut fake = Fake::new();
    let mut kb = keyboard(&mut fake);
    kb.set_settings(Settings::default()).unwrap();
    kb.sync_clock_now().unwrap();
    assert_eq!(fake.heads(), ["0418", "0417", "0001", "0402", "0418", "0428", "0001", "0402"]);
    assert_eq!(fake.sent[1][2], 0x01);
}

#[test]
fn upload_writes_pages_with_progress() {
    let mut fake = Fake::new();
    let frames = Frames::from_image(&image::DynamicImage::new_rgb8(240, 135), Fit::Fill);
    let mut seen = Vec::new();
    let report = keyboard(&mut fake).upload(&frames, 1, "test", |i, n| seen.push((i, n))).unwrap();
    assert_eq!(report.pages, 16);
    assert_eq!(report.unacknowledged, 0);
    assert_eq!(fake.heads(), ["0418", "0472", "0402"]);
    assert_eq!(&fake.sent[1][8..10], &[16, 0]);
    assert_eq!(fake.pages.len(), 16);
    assert!(fake.pages.iter().all(|p| p.len() == 4096));
    assert_eq!(seen.last(), Some(&(16, 16)));
}

#[test]
fn live_frame() {
    let mut fake = Fake::new();
    let frame = layout::keys().iter().map(|k| (k.light_index, Rgb::WHITE)).collect();
    keyboard(&mut fake).live_frame(&frame).unwrap();
    assert_eq!(fake.heads().first().map(String::as_str), Some("0420"));
    assert_eq!(fake.sent.len(), 1 + 8 + 1);
}

#[test]
fn missing_ack_is_an_error() {
    let mut fake = Fake { ack: false, ..Fake::new() };
    let err = keyboard(&mut fake).set_effect(&EffectConfig::default()).unwrap_err();
    assert!(matches!(err, Error::NoAck { command: [0x04, 0x18], .. }), "{err}");
}

#[test]
fn bad_input_sends_nothing() {
    let mut fake = Fake::new();
    let err = keyboard(&mut fake).remap(Layer::Normal, [("nokey", Action::Default)]).unwrap_err();
    assert!(matches!(err, Error::Invalid(_)));
    assert_eq!(fake.sent, Vec::<Packet>::new());
}

fn packets(data: &[u8]) -> impl Iterator<Item = Packet> {
    data.chunks(64).map(|c| {
        let mut p = [0; 64];
        p[..c.len()].copy_from_slice(c);
        p
    })
}

#[test]
fn reads_are_framed_by_begin_and_apply() {
    let mut fake = Fake::new();
    fake.data.extend(packets(&Settings::default().packet()));
    assert_eq!(keyboard(&mut fake).read_settings().unwrap(), Settings::default());
    assert_eq!(fake.heads(), ["0418", "0416", "0402"]);
    assert_eq!(fake.sent[1][8], 1);
    assert!(fake.data.is_empty());
}

#[test]
fn read_info() {
    let mut fake = Fake::new();
    fake.data.extend(packets(&[0x40, 0x30, 0, 0, 0x45, 0x0c, 0x0a, 0x80, 0x00, 0x01]));
    let info = keyboard(&mut fake).read_info().unwrap();
    assert_eq!(info, DeviceInfo { vid: 0x0c45, pid: 0x800a, version: 0x0100 });
}

#[test]
fn per_key_lighting_reads_the_colour_table_too() {
    let mut fake = Fake::new();
    let mut mode = [0; 64];
    mode[0] = 0x80;
    mode[9] = 3;
    let w = layout::find("w").unwrap().light_index;
    let colors = BTreeMap::from([(w, Rgb::new(255, 0, 0))]);
    fake.data.push_back(mode);
    fake.data.extend(packets(&perkey::table(&colors).unwrap()));
    let lighting = keyboard(&mut fake).read_lighting().unwrap();
    assert_eq!(lighting, Lighting::PerKey { brightness: Level::try_from(3).unwrap(), colors });
    assert_eq!(fake.heads(), ["0418", "0412", "0402", "0418", "0422", "0402"]);
    assert_eq!(fake.sent[4][8], 9);
}

#[test]
fn read_remap_decodes_the_table() {
    let mut fake = Fake::new();
    let end = layout::find("end").unwrap().key_index;
    let remaps = BTreeMap::from([(end, "x".parse::<Action>().unwrap())]);
    fake.data.extend(packets(&nova75::remap::table(&remaps).unwrap()));
    assert_eq!(keyboard(&mut fake).read_remap().unwrap(), remaps);
    assert_eq!(fake.heads(), ["0418", "0410", "0402"]);
}

#[test]
fn read_accepts_data_without_a_leading_ack() {
    let mut fake = Fake { read_reply: ReadReply::DataFirst, ..Fake::new() };
    fake.data.extend(packets(&Settings::default().packet()));
    assert_eq!(keyboard(&mut fake).read_settings().unwrap(), Settings::default());
    assert!(fake.data.is_empty());
}

#[test]
fn a_refused_read_still_closes_the_transaction() {
    let mut fake = Fake { read_reply: ReadReply::Refuse, ..Fake::new() };
    let err = keyboard(&mut fake).read_settings().unwrap_err();
    assert!(matches!(err, Error::NoAck { command: [0x04, 0x16], .. }), "{err}");
    assert_eq!(fake.heads(), ["0418", "0416", "0402"]);
}

#[test]
fn read_macros_requests_the_whole_area() {
    let mut fake = Fake::new();
    let hi = nova75::macros::compile(&["text:hi".parse::<Step>().unwrap()]).unwrap();
    let mut area = nova75::macros::buffer(std::slice::from_ref(&hi)).unwrap();
    area.resize(48 * 64, 0xFF);
    fake.data.extend(packets(&area));
    assert_eq!(keyboard(&mut fake).read_macros().unwrap(), BTreeMap::from([(0, hi)]));
    assert_eq!(fake.heads(), ["0418", "0414", "0402"]);
    assert_eq!(fake.sent[1][8], 48);
}
