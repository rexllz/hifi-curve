//! LADSPA host adapter. No system calls, logging, locks or heap allocation in run().
use crate::{Engine, Profile, START_PROFILE};
use std::{ffi::c_ulong, ptr, sync::OnceLock};
use tympan_ladspa::{
    InstantiateError, Plugin,
    descriptor::{Callbacks, DescriptorBundle},
    entry,
    port::{PortDefault, PortDescriptor, Ports},
    raw::{Descriptor, Handle},
    realtime::RealtimeContext,
};

struct Curve(
    Engine,
    #[cfg(feature = "neural")] Option<crate::meter::Meter>,
    #[cfg(feature = "neural")] Option<crate::meter::Ticket>,
);
const LATENCY: usize = 5;

fn multirate() -> bool {
    std::env::var(crate::AIR_BRIDGE_ENV).as_deref() == Ok("1")
}

fn film() -> bool {
    cfg!(feature = "neural")
        && std::env::var(crate::meter::ENV).is_ok_and(|name| crate::meter::is_film(&name))
        && matches!(
            std::env::var(START_PROFILE).as_deref(),
            Ok("eq-air" | "air-only")
        )
}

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
                .with_bounds(0., (Profile::ALL.len() - 1) as f32),
            PortDescriptor::control_output("latency")
                .integer()
                // The longest supported plan uses 17,664 frames at 192 kHz.
                .with_bounds(0., 17664.),
        ];
        PORTS
    }
    fn instantiate(rate: u32) -> Result<Self, InstantiateError> {
        let engine = Engine::for_graph(rate, Profile::Balanced, multirate());
        #[cfg(feature = "neural")]
        let (engine, meter) = match std::env::var(crate::meter::ENV) {
            Ok(name) => {
                let meter = crate::meter::Meter::connect(&name)
                    .map_err(|_| InstantiateError::Other("playback route unavailable"))?;
                (
                    if crate::meter::is_classic(&name) {
                        engine.with_routed_classic()
                    } else if film() {
                        engine.with_film()
                    } else {
                        engine.with_adaptive(crate::adaptive::Network::bundled())
                    },
                    Some(meter),
                )
            }
            Err(_) => (engine, None),
        };
        Ok(Self(
            match std::env::var(crate::EQ_ENV)
                .ok()
                .and_then(|s| crate::eq::parse(&s).ok())
            {
                Some(weights) => engine.with_eq(weights),
                None => engine,
            },
            #[cfg(feature = "neural")]
            meter,
            #[cfg(feature = "neural")]
            None,
        ))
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
        *ports.control_output(LATENCY) = self.0.latency() as f32;
        #[cfg(feature = "neural")]
        if let Some(meter) = &self.1 {
            let ticket = meter.ticket();
            if self.2 != Some(ticket) {
                self.0.change_route(ticket.route());
                self.2 = Some(ticket);
            }
        }
        for i in 0..frames {
            let x = [ports.audio_input(0)[i], ports.audio_input(1)[i]];
            let [l, r] = self.0.process(x);
            ports.audio_output(2)[i] = l;
            ports.audio_output(3)[i] = r;
        }
        #[cfg(feature = "neural")]
        if let (Some(meter), Some(ticket)) = (&self.1, self.2) {
            // Clear a prior clock's reading while inactive or warming up.
            meter.publish(ticket, self.0.report());
        }
    }
}
// PipeWire samples the latency control immediately after LADSPA activation.
// The safe Plugin::activate hook has no ports. Retain only the output slot
// around the normal framework shims. Other hosts may activate before binding
// any ports. Never read a control or audio buffer before the first run.
struct Binding {
    inner: Handle,
    latency: *mut f32,
    initial: Option<f32>,
}

unsafe extern "C" fn create(desc: *const Descriptor, rate: c_ulong) -> Handle {
    // SAFETY: the descriptor and sample rate come from our own callback table.
    let inner = unsafe { entry::instantiate_shim::<Curve>(desc, rate) };
    if inner.is_null() {
        return ptr::null_mut();
    }
    let initial = std::env::var(START_PROFILE).ok().and_then(|mode| {
        Profile::ALL
            .into_iter()
            .find(|p| p.name() == mode)
            .map(|p| p.plan_for(rate as u32, multirate(), film()).1 as f32)
    });
    Box::into_raw(Box::new(Binding {
        inner,
        latency: ptr::null_mut(),
        initial,
    }))
    .cast()
}

unsafe extern "C" fn connect(handle: Handle, port: c_ulong, data: *mut f32) {
    // SAFETY: the host serializes access and keeps each port live until the
    // next connection to that port or destruction of this instance.
    unsafe {
        let binding = &mut *handle.cast::<Binding>();
        if port as usize == LATENCY {
            binding.latency = data;
        }
        entry::connect_port_shim::<Curve>(binding.inner, port, data);
    }
}

unsafe extern "C" fn activate(handle: Handle) {
    // SAFETY: a connected output is one writable scalar. A host is allowed to
    // activate before connect, so a missing output must be left alone.
    unsafe {
        let binding = &*handle.cast::<Binding>();
        entry::activate_shim::<Curve>(binding.inner);
        if let Some(delay) = binding.initial
            && !binding.latency.is_null()
        {
            binding.latency.write(delay);
        }
    }
}

unsafe extern "C" fn run(handle: Handle, frames: c_ulong) {
    // SAFETY: run is called with live, connected ports by the LADSPA host.
    unsafe { entry::run_shim::<Curve>((*handle.cast::<Binding>()).inner, frames) }
}

unsafe extern "C" fn deactivate(handle: Handle) {
    // SAFETY: the inner instance stays live until cleanup.
    unsafe { entry::deactivate_shim::<Curve>((*handle.cast::<Binding>()).inner) }
}

unsafe extern "C" fn cleanup(handle: Handle) {
    // SAFETY: cleanup consumes the unique handle returned by create once.
    unsafe {
        let binding = Box::from_raw(handle.cast::<Binding>());
        entry::cleanup_shim::<Curve>(binding.inner);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn ladspa_descriptor(index: c_ulong) -> *const Descriptor {
    static TABLE: OnceLock<DescriptorBundle<Curve>> = OnceLock::new();
    if index != 0 {
        return ptr::null();
    }
    TABLE
        .get_or_init(|| {
            DescriptorBundle::build(Callbacks {
                instantiate: create,
                connect_port: connect,
                run,
                cleanup,
                activate: Some(activate),
                deactivate: Some(deactivate),
            })
        })
        .descriptor_ptr()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_early_activation_rebinding_and_the_first_audio_block() {
        let desc = ladspa_descriptor(0);
        assert!(!desc.is_null());
        assert!(ladspa_descriptor(1).is_null());
        let mut ports = [0.25, -0.125, 0., 0., Profile::Balanced as u8 as f32, -1.];
        let mut another = -1.;
        // SAFETY: the instance belongs only to this test. All six writable
        // slots stay live and bound for the call to run. The early activation
        // deliberately precedes connection, as permitted by LADSPA.
        unsafe {
            let d = &*desc;
            let handle = d.instantiate.unwrap()(desc, 48000);
            assert!(!handle.is_null());
            (*handle.cast::<Binding>()).initial = Some(56.);
            d.activate.unwrap()(handle);
            d.deactivate.unwrap()(handle);
            for (slot, data) in ports.iter_mut().enumerate() {
                d.connect_port.unwrap()(handle, slot as c_ulong, data);
            }
            d.activate.unwrap()(handle);
            assert_eq!(ports[LATENCY], 56.);
            assert_eq!(ports[..4], [0.25, -0.125, 0., 0.]);
            d.deactivate.unwrap()(handle);
            ports[LATENCY] = -2.;
            d.connect_port.unwrap()(handle, LATENCY as c_ulong, &mut another);
            d.activate.unwrap()(handle);
            assert_eq!(another, 56.);
            assert_eq!(ports[LATENCY], -2.);
            d.run.unwrap()(handle, 1);
            assert_eq!(another, 56.);
            assert_eq!(&ports[2..4], &[0., 0.]);
            d.deactivate.unwrap()(handle);
            d.cleanup.unwrap()(handle);
        }
    }
}
