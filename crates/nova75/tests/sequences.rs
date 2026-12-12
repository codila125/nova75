//! Full command sequences against a fake keyboard, through the public API.

use std::time::Duration;

use nova75::{
    Action, Device, Effect, EffectConfig, Error, Fit, Frames, Layer, Level, Nova75, Packet, Result, Rgb,
    Settings, State, Step, Transport, layout,
};

/// Records everything sent; replies echo the command with an ACK (or without, if `ack` is false).
#[derive(Default)]
struct Fake {
    sent: Vec<Packet>,
    pages: Vec<Vec<u8>>,
    ack: bool,
}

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
        Ok(())
    }

    fn get_feature(&mut self) -> Result<Packet> {
        let mut reply = *self.sent.last().unwrap_or(&[0; 64]);
        reply[3] = u8::from(self.ack);
        Ok(reply)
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
