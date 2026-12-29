//! LADSPA host adapter. No system calls, logging, locks or heap allocation in run().
use crate::{Engine, Profile};
use tympan_ladspa::{
    InstantiateError, Plugin, plugin_entry,
    port::{PortDefault, PortDescriptor, Ports},
    realtime::RealtimeContext,
};

struct Curve(Engine);

impl Plugin for Curve {
    // Private development range. The launcher always selects by explicit path and label.
    const UNIQUE_ID: u32 = 0x48f1c802;
    const LABEL: &'static str = "hifi_curve";
    const NAME: &'static str = "Hi-Fi Curve";
    const MAKER: &'static str = "Hi-Fi Curve contributors";
    const COPYRIGHT: &'static str = "MIT";
    fn ports() -> &'static [PortDescriptor] {
        static PORTS: &[PortDescriptor] = &[
            PortDescriptor::audio_input("Input L"),
            PortDescriptor::audio_input("Input R"),
            PortDescriptor::audio_output("Output L"),
            PortDescriptor::audio_output("Output R"),
            PortDescriptor::control_input("Profile")
                .integer()
                .with_default(PortDefault::Zero)
                .with_bounds(0., 4.),
            PortDescriptor::control_output("latency")
                .integer()
                .with_bounds(0., 512.),
        ];
        PORTS
    }
    fn instantiate(rate: u32) -> Result<Self, InstantiateError> {
        Ok(Self(Engine::new(rate, Profile::Balanced)))
    }
    fn activate(&mut self) {
        self.0.reset();
    }
    fn run(&mut self, _rt: &RealtimeContext, frames: usize, ports: &mut Ports<'_>) {
        let index = ports.control_input(4).round() as usize;
        self.0.set_profile(
            Profile::ALL
                .get(index)
                .copied()
                .unwrap_or(Profile::Balanced),
        );
        *ports.control_output(5) = self.0.latency() as f32;
        for i in 0..frames {
            let x = [ports.audio_input(0)[i], ports.audio_input(1)[i]];
            let [l, r] = self.0.process(x);
            ports.audio_output(2)[i] = l;
            ports.audio_output(3)[i] = r;
        }
    }
}
plugin_entry!(Curve);
