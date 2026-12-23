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
            KSPIN_DATAFLOW,
            KSPIN_COMMUNICATION,
            KSPIN_CINSTANCES,

            SPEAKER_FRONT_LEFT,
            SPEAKER_FRONT_RIGHT,
        },
        Foundation::{GENERIC_WRITE, STATUS_DEVICE_BUSY}, // For rendering data (see `try_open_render_pin` below)
    },
};

use winks::{
    types::{WinResult, WaveFilterInstance},
    wavefmt::WaveFormatExtensible,
    enumerate::DeviceSearch,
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
            KSCATEGORY_CLOCK          => "CLOCK",
            _ => "<Other>",
        };

        println!("    pin {pin_id}: dataflow={audio_dir} comm={comm_dir} category={category}");
        println!("                instances: current={} possible={}", instances.CurrentCount, instances.PossibleCount);
        println!("      global    instances: current={} possible={}", global_instances.CurrentCount, global_instances.PossibleCount);
        println!("      necessary instances: {necessary}");
    }
    Ok(())
}

fn main() -> WinResult<()> {
    let search = DeviceSearch::new(KSCATEGORY_AUDIO)?;
    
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
        let dataflow: KSPIN_DATAFLOW = filter.get_pin_factory_property(pin_id, KSPROPERTY_PIN_DATAFLOW)?;
        if dataflow == KSPIN_DATAFLOW_IN { // data flows into the pin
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

    // 48 kHz stereo 16-bit PCM (FL&FR)
    let format = WaveFormatExtensible::pcm(
        48_000,
        2,
        16,
        16,
        SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT
    );

    // for rendering (output), data flows into the pin, so we're writing data: GENERIC_WRITE
    match filter.open_pin(pin_id, GENERIC_WRITE, &format) {
        Ok(_pin) => {
            println!("  opened pin {pin_id} OK");
            // pin dropped here -> closed automatically
        }
        Err(status) if status == STATUS_DEVICE_BUSY => {
            println!("  pin {pin_id}: STATUS_DEVICE_BUSY: Probably hogged by audiodg.exe (WASAPI engine)");
        }
        Err(status) => {
            println!("  pin {pin_id}: open failed: {status:?}");
        }
    }
    Ok(())
}