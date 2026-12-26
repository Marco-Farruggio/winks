use windows::{
    core::{GUID, HRESULT},
    Win32::{
        Media::KernelStreaming::{
            KSCATEGORY_AUDIO,
            KSCATEGORY_RENDER,
            KSCATEGORY_CAPTURE,
            KSCATEGORY_CLOCK,
            KSCATEGORY_DATACOMPRESSOR,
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
        Foundation::{GENERIC_WRITE, STATUS_DEVICE_BUSY},
    },
};

use winks::{
    enumerate::DeviceSearch,
    types::{WinResult, WaveFilterInstance},
    stream::{LoopingStream, LoopingStreamState},
    wavefmt::WaveFormat,
};

fn query_pins(filter: &WaveFilterInstance) -> WinResult<()> {
    let n = filter.npins()?;
    println!("  pin factories: {n}");

    for pin_id in 0..n {
        let dataflow:         KSPIN_DATAFLOW      = filter.get_pin_factory_property(pin_id, KSPROPERTY_PIN_DATAFLOW          )?;
        let comm:             KSPIN_COMMUNICATION = filter.get_pin_factory_property(pin_id, KSPROPERTY_PIN_COMMUNICATION     )?;
        let instances:        KSPIN_CINSTANCES    = filter.get_pin_factory_property(pin_id, KSPROPERTY_PIN_CINSTANCES        )?;
        let global_instances: KSPIN_CINSTANCES    = filter.get_pin_factory_property(pin_id, KSPROPERTY_PIN_GLOBALCINSTANCES  )?;
        let necessary: u32                        = filter.get_pin_factory_property(pin_id, KSPROPERTY_PIN_NECESSARYINSTANCES)?;
        let category: GUID                        = filter.get_pin_factory_property(pin_id, KSPROPERTY_PIN_CATEGORY          )?;
        let name                          = filter.get_pin_name(pin_id).unwrap_or("Unknown".into());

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
            KSCATEGORY_RENDER         => "RENDER",
            KSCATEGORY_CAPTURE        => "CAPTURE",
            KSCATEGORY_AUDIO          => "AUDIO",
            KSCATEGORY_BRIDGE         => "BRIDGE",
            KSCATEGORY_DATACOMPRESSOR => "DATA COMPRESSOR",
            KSCATEGORY_CLOCK          => "CLOCK",
            other => &format!("<Other: {other:?}>"),
        };

        println!("    pin {pin_id}: dataflow={audio_dir} comm={comm_dir} category={category}");
        println!("      name: {name}");
        println!("                instances: current={} possible={}", instances.CurrentCount, instances.PossibleCount);
        println!("      global    instances: current={} possible={}", global_instances.CurrentCount, global_instances.PossibleCount);
        println!("      necessary instances: {necessary}");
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
        let dataflow:      KSPIN_DATAFLOW      = filter.get_pin_factory_property(pin_id, KSPROPERTY_PIN_DATAFLOW     )?;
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
    
    // the other main two ways of obtaining a wave_format to open a pin with, uncomment then if you'd like to try
    // ask the pin for its 'default' format
    // let wave_format = match filter.negotiate_format_wildcard(pin_id) {
    //     Ok(b) => b,
    //     Err(e) => {
    //         println!("  pin {pin_id}: PROPOSEDATAFORMAT failed: {e}");
    //         return Ok(());
    //     }
    // };
    // println!("  pin {pin_id}: default format is {wave_format:?}");
    // let wave_format = filter.get_pin_default_format(pin_id)?;

    let wave_format = WaveFormat::pcm(48_000, 2, 16, Some(16), Some(0x3));
    match filter.open_pin(pin_id, KSINTERFACE_STANDARD_LOOPED_STREAMING, GENERIC_WRITE, &wave_format) {
        Ok(pin) => {
            println!("  opened pin {pin_id} OK");
            match LoopingStream::new(&pin, 1024, 2, wave_format.block_align()) {
                Ok(mut stream) => {
                    match play_sine(&mut stream) {
                        Err(e) => {
                            println!("An error occured mid-stream: {e}")
                        }
                        Ok(()) => {} // Could use the new ! type
                    }
                }
                Err(e) => {
                    println!("Failed to create a stream: {e}")
                }
            }
            // pin drops here -> closed automatically
        }
        Err(e) if e.code() == HRESULT::from_nt(STATUS_DEVICE_BUSY.0) => {
            println!("  pin {pin_id}: STATUS_DEVICE_BUSY — audiodg owns it");
        }
        Err(e) => {
            println!("  pin {pin_id}: open failed: {e}");
        }
    }
    Ok(())
}

use std::f32::consts::TAU;
use std::sync::atomic::{fence, AtomicU32, Ordering};

pub struct AtomicF32(AtomicU32);

impl AtomicF32 {
    pub const fn new(value: f32) -> Self {
        Self(AtomicU32::new(value.to_bits()))
    }

    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }

    pub fn set(&self, value: f32) {
        self.0.store(value.to_bits(), Ordering::Relaxed);
    }
}

static PHASE: AtomicF32 = AtomicF32::new(0.0);

// hardcoded for 48kHz stereo 16-bit for the sake of example simplicity
pub fn play_sine(stream: &mut LoopingStream) -> WinResult<()> {
    stream.set_state(LoopingStreamState::Aquire)?;
    stream.set_state(LoopingStreamState::Pause)?;
    fill_half_sine(stream, 0);
    fill_half_sine(stream, 1);
    stream.set_state(LoopingStreamState::Run)?;

    loop {
        stream.wait_for_notification(1000)?;
        let playing_half = (stream.play_offset()? >= stream.buffer_size() / 2) as usize;
        fill_half_sine(stream, 1 - playing_half);
    }
}

fn fill_half_sine(stream: &mut LoopingStream, half: usize) {
    assert!(half < 2);

    let half_bytes = stream.buffer_size() / 2;
    let step = TAU * 440.0 / 48_000.0;
    let mut phase = PHASE.get();

    let dst = unsafe { stream.buffer_ptr_mut().add(half * half_bytes) }.cast::<i16>();

    for i in 0..half_bytes / 4 {
        let sample = (phase.sin() * 0.1 * i16::MAX as f32) as i16;
        unsafe {
            dst.add(i * 2    ).write_volatile(sample);
            dst.add(i * 2 + 1).write_volatile(sample);
        }
        phase = (phase + step) % TAU;
    }

    PHASE.set(phase);

    if stream.barrier() {
        fence(Ordering::SeqCst);
    }
}