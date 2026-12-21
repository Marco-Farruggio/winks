use windows::{
    core::GUID,
    Win32::{
        Media::KernelStreaming::{
            KSCATEGORY_AUDIO,
            KSCATEGORY_RENDER,
            KSCATEGORY_CAPTURE,
            KSCATEGORY_CLOCK,
            KSCATEGORY_DATACOMPRESSOR,
            KSCATEGORY_BRIDGE,
            KSPROPSETID_Pin,
            KSPROPERTY_PIN_CTYPES,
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
        },
        Foundation::{CloseHandle, HANDLE},
    },
};

use winks::{
    enumerate::DeviceSearch,
    props::{get_pin_property, get_filter_property},
    types::WinResult,
};

fn query_pins(h: HANDLE) -> WinResult<()> {
    let n = pin_count(h)?;
    println!("  pin factories: {n}");

    for pin_id in 0..n {
        let dataflow:         KSPIN_DATAFLOW      = get_pin_property(h, pin_id, KSPROPERTY_PIN_DATAFLOW          .0 as u32)?;
        let comm:             KSPIN_COMMUNICATION = get_pin_property(h, pin_id, KSPROPERTY_PIN_COMMUNICATION     .0 as u32)?;
        let instances:        KSPIN_CINSTANCES    = get_pin_property(h, pin_id, KSPROPERTY_PIN_CINSTANCES        .0 as u32)?;
        let global_instances: KSPIN_CINSTANCES    = get_pin_property(h, pin_id, KSPROPERTY_PIN_GLOBALCINSTANCES  .0 as u32)?;
        let necessary: u32                        = get_pin_property(h, pin_id, KSPROPERTY_PIN_NECESSARYINSTANCES.0 as u32)?;
        let category: GUID                        = get_pin_property(h, pin_id, KSPROPERTY_PIN_CATEGORY          .0 as u32)?;

        let df = match dataflow.0 {
            x if x == KSPIN_DATAFLOW_IN .0 => "IN",
            x if x == KSPIN_DATAFLOW_OUT.0 => "OUT",
            _ => "<Invalid>",
        };
        let cm = match comm.0 {
            x if x == KSPIN_COMMUNICATION_NONE  .0 => "NONE",
            x if x == KSPIN_COMMUNICATION_SINK  .0 => "SINK",
            x if x == KSPIN_COMMUNICATION_SOURCE.0 => "SOURCE",
            x if x == KSPIN_COMMUNICATION_BOTH  .0 => "BOTH",
            x if x == KSPIN_COMMUNICATION_BRIDGE.0 => "BRIDGE",
            _ => "<Invalid>",
        };
        let cat = match category {
            g if g == KSCATEGORY_RENDER         => "RENDER",
            g if g == KSCATEGORY_CAPTURE        => "CAPTURE",
            g if g == KSCATEGORY_AUDIO          => "AUDIO",
            g if g == KSCATEGORY_BRIDGE         => "BRIDGE",
            g if g == KSCATEGORY_DATACOMPRESSOR => "DATA COMPRESSOR",
            g if g == KSCATEGORY_CLOCK          => "Clock",
            _ => "<Other>",
        };

        println!("    pin {pin_id}: dataflow={df} comm={cm} category={cat}");
        println!("                instances: current={} possible={}",        instances.CurrentCount,        instances.PossibleCount);
        println!("      global    instances: current={} possible={}", global_instances.CurrentCount, global_instances.PossibleCount);
        println!("      necessary instances: {necessary}");
    }
    Ok(())
}

fn pin_count(h: HANDLE) -> WinResult<u32> {
    get_filter_property(h, KSPROPSETID_Pin, KSPROPERTY_PIN_CTYPES.0 as u32)
}

fn main() -> WinResult<()> {
    let search = DeviceSearch::new(KSCATEGORY_AUDIO)?;
    
    for (index, path) in search.interfaces().filter_map(Result::ok).enumerate() {
        println!("filter {index}: [{:?}] {:?}", path.bus(), path.name());

        let handle = match path.try_open() {
            Ok(h) => h,
            Err(e) => { println!("{e}"); break }
        };

        if let Err(e) = query_pins(handle) {
            println!("Error querying pins: {e}");
        }
        let _ = unsafe { CloseHandle(handle) };
    }

    Ok(())
}