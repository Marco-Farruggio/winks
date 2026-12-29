use windows::{
    core::GUID,
    Win32::{
        Media::KernelStreaming::{
            KSCATEGORY_AUDIO,
            KSCATEGORY_RENDER,
            KSCATEGORY_CAPTURE,
            KSCATEGORY_CLOCK,
            KSCATEGORY_BRIDGE,

            KSPROPERTY_PIN_CINSTANCES,
            KSPROPERTY_PIN_COMMUNICATION,
            KSPROPERTY_PIN_DATAFLOW,
            KSPROPERTY_PIN_GLOBALCINSTANCES,
            KSPROPERTY_PIN_NECESSARYINSTANCES,
            KSPROPERTY_PIN_CATEGORY,

            KSPIN_DATAFLOW_IN,
            KSPIN_DATAFLOW_OUT,

            KSPIN_COMMUNICATION_NONE,
            KSPIN_COMMUNICATION_SINK,
            KSPIN_COMMUNICATION_SOURCE,
            KSPIN_COMMUNICATION_BOTH,
            KSPIN_COMMUNICATION_BRIDGE,

            KSINTERFACE_STANDARD_LOOPED_STREAMING,

            KSPIN_DATAFLOW,
            KSPIN_COMMUNICATION,
            KSPIN_CINSTANCES,
        },
        Foundation::GENERIC_WRITE,
    },
};

use winks::{
    stream::{LoopingStream, LoopingStreamState},
    filter::WaveFilterInstance,
    enumerate::DeviceSearch,
    errors::WinResult,
};

fn query_pins(filter: &WaveFilterInstance) -> WinResult<()> {
    let n = filter.npins()?;
    println!("  pin factories: {n}");

    for pin_id in 0..n {
        let dataflow:         KSPIN_DATAFLOW              = filter.get_pin_factory_property(pin_id, KSPROPERTY_PIN_DATAFLOW          )?;
        let comm:             KSPIN_COMMUNICATION         = filter.get_pin_factory_property(pin_id, KSPROPERTY_PIN_COMMUNICATION     )?;
        let instances:        WinResult<KSPIN_CINSTANCES> = filter.get_pin_factory_property(pin_id, KSPROPERTY_PIN_CINSTANCES        );
        let global_instances: WinResult<KSPIN_CINSTANCES> = filter.get_pin_factory_property(pin_id, KSPROPERTY_PIN_GLOBALCINSTANCES  );
        let necessary:        WinResult<u32>              = filter.get_pin_factory_property(pin_id, KSPROPERTY_PIN_NECESSARYINSTANCES);
        let category:         WinResult<GUID>             = filter.get_pin_factory_property(pin_id, KSPROPERTY_PIN_CATEGORY          );
        let name                                  = filter.get_pin_name(pin_id).unwrap_or("Unknown".into());

        let audio_dir = match dataflow {
            KSPIN_DATAFLOW_IN  => "IN",
            KSPIN_DATAFLOW_OUT => "OUT",
            _ => "<Invalid>",
        };
        let comm_dir: &str = match comm {
            KSPIN_COMMUNICATION_NONE   => "NONE",
            KSPIN_COMMUNICATION_SINK   => "SINK",
            KSPIN_COMMUNICATION_SOURCE => "SOURCE",
            KSPIN_COMMUNICATION_BOTH   => "BOTH",
            KSPIN_COMMUNICATION_BRIDGE => "BRIDGE",
            _ => "<Invalid>",
        };
        let category = match category {
            Ok(KSCATEGORY_RENDER)         => "RENDER",
            Ok(KSCATEGORY_CAPTURE)        => "CAPTURE",
            Ok(KSCATEGORY_AUDIO)          => "AUDIO",
            Ok(KSCATEGORY_BRIDGE)         => "BRIDGE",
            Ok(KSCATEGORY_CLOCK)          => "CLOCK",
            other => &format!("<Other: {other:?}>"),
        };

        println!("    pin {pin_id}: dataflow={audio_dir} comm={comm_dir} category={category}");
        println!("      name: {name}");
        let counts = |r: WinResult<KSPIN_CINSTANCES>| r.map(|c| (c.CurrentCount, c.PossibleCount));
        println!("      instances (current, possible): {:?}", counts(instances));
        println!("      global    (current, possible): {:?}", counts(global_instances));
        println!("      necessary instances: {necessary:?}");
    }
    Ok(())
}

fn main() -> WinResult<()> {
    let search = DeviceSearch::new(KSCATEGORY_RENDER)?;
    
    for (index, path) in search.interfaces().filter_map(Result::ok).enumerate() {
        println!("filter {index}: [{:?}] {:?}", path.bus(), path.name());

        let wave_filter_instance = match WaveFilterInstance::open(&path) {
            Ok(wfi) => wfi,
            Err(e) => { println!("{e}"); break }
        };

        if let Err(e) = query_pins(&wave_filter_instance) {
            println!("Error querying pins: {e}");
        }
        if let Err(e) = try_open_render_pin(&wave_filter_instance) {
            println!("Error opening pin: {e}");
        }
    }

    Ok(())
}

fn find_render_pin(filter: &WaveFilterInstance) -> WinResult<Option<u32>> {
    for pin_id in 0..filter.npins()? {
        let dataflow:      KSPIN_DATAFLOW      = filter.get_pin_factory_property(pin_id, KSPROPERTY_PIN_DATAFLOW)?;
        let communication: KSPIN_COMMUNICATION = filter.get_pin_factory_property(pin_id, KSPROPERTY_PIN_COMMUNICATION)?;

        if dataflow == KSPIN_DATAFLOW_IN && communication == KSPIN_COMMUNICATION_SINK { // data flows into the pin
            return Ok(Some(pin_id))
        }
    }
    Ok(None)
}

fn try_open_render_pin(filter: &WaveFilterInstance) -> WinResult<()> {
    let Some(pin_id) = find_render_pin(filter)? else {
        println!("  no render pin");
        return Ok(());
    };
    println!("  render pin: {pin_id}");

    let wave_format = match filter.negotiate_format_wildcard(pin_id) {
        Ok(b) => b,
        Err(e) => {
            println!("  pin {pin_id}: PROPOSEDATAFORMAT failed: {e}");
            return Ok(());
        }
    };
    println!("  pin {pin_id}: default format is {wave_format:?}");

    // let wave_format = WaveFormat::pcm(48_000, 2, 16, Some(16), Some(0x3));
    // let wave_format = filter.get_pin_default_format(pin_id)?;
    match filter.open_pin(pin_id, KSINTERFACE_STANDARD_LOOPED_STREAMING, GENERIC_WRITE, &wave_format) {
        Ok(pin) => {
            println!("  opened pin {pin_id} OK");
            match LoopingStream::new(pin, 1024, 2, wave_format.block_align()) {
                Ok(mut stream) => {
                    match play_sine(&mut stream) {
                        Err(e) => {
                            println!("An error occured mid-stream: {e}")
                        }
                        Ok(()) => {}
                    }
                    // stream drops here -> stops stream -> pin drops here -> closed automatically
                }
                Err(e) => {
                    println!("Failed to create a stream: {e}")
                }
            }
        }
        Err(e) => {
            println!("  pin {pin_id}: open failed: {e} (Likely owned by WASAPI audiodg.exe)");
        }
    }
    Ok(())
}

use std::f32::consts::TAU;
use std::sync::atomic::{fence, Ordering};

pub fn play_sine(stream: &mut LoopingStream) -> WinResult<()> {
    let mut phase = 0.0;

    stream.set_state(LoopingStreamState::Aquire)?;
    stream.set_state(LoopingStreamState::Pause)?;
    fill_half_sine(stream, 0, &mut phase);
    fill_half_sine(stream, 1, &mut phase);
    stream.set_state(LoopingStreamState::Run)?;

    loop {
        stream.wait_for_notification(1000)?;
        let playing_half = (stream.play_offset()? >= stream.buffer_size() / 2) as usize;
        fill_half_sine(stream, 1 - playing_half, &mut phase);
    }
}

fn fill_half_sine(stream: &mut LoopingStream, half: usize, phase: &mut f32) {
    assert!(half < 2);

    let half_bytes = stream.buffer_size() / 2;
    let step = TAU * 440.0 / 48_000.0;

    let dst = unsafe { stream.buffer_ptr_mut().add(half * half_bytes) }.cast::<i16>();

    for i in 0..half_bytes / 4 {
        let sample = (phase.sin() * 0.1 * i16::MAX as f32) as i16;
        unsafe {
            dst.add(i * 2    ).write_volatile(sample);
            dst.add(i * 2 + 1).write_volatile(sample);
        }
        *phase = (*phase + step) % TAU;
    }

    if stream.barrier() {
        fence(Ordering::SeqCst);
    }
}