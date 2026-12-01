//! What the computer plays, on a Mac: a Core Audio process tap of an output device, in a private aggregate device that
//! cpal reads as any input. cpal makes its own only for an output with no input, so a headset that is one device both
//! ways would give its microphone; this one takes what the output plays, whatever else the device has.

use cpal::traits::{DeviceTrait, HostTrait};
use cpal::{DeviceId, HostId};
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_audio::{
    AudioHardwareCreateAggregateDevice, AudioHardwareCreateProcessTap, AudioHardwareDestroyAggregateDevice,
    AudioHardwareDestroyProcessTap, AudioObjectID, CATapDescription, CATapMuteBehavior,
    kAudioAggregateDeviceIsPrivateKey, kAudioAggregateDeviceNameKey, kAudioAggregateDeviceTapAutoStartKey,
    kAudioAggregateDeviceTapListKey, kAudioAggregateDeviceUIDKey, kAudioSubTapDriftCompensationKey, kAudioSubTapUIDKey,
};
use objc2_core_foundation::CFDictionary;
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString};
use std::ffi::CStr;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// The start of the taps' device ids, which the window's lists leave out
pub(super) const ID_PREFIX: &str = "dev.drezimo.tap.";
/// A new aggregate device shows among the devices after about 25 ms
const SHOWS_WITHIN: Duration = Duration::from_secs(1);

static TAPS: AtomicU32 = AtomicU32::new(0);

/// A tap and its aggregate device, both gone when dropped: it must outlive the stream that records from it
pub(super) struct Tap {
    tap: AudioObjectID,
    aggregate: AudioObjectID,
}

impl Tap {
    /// The device that hears what `output` plays, and the tap behind it
    pub(super) fn of(host: &cpal::Host, output: &cpal::Device) -> Result<(cpal::Device, Tap), String> {
        let output_id = output.id().map_err(|error| error.to_string())?.to_string();
        let output_uid = output_id.split_once(':').map_or(output_id.as_str(), |(_, uid)| uid);
        // Every program, the app's own included, on the output's first stream, still heard on it
        let description = unsafe {
            let processes: Retained<NSArray<NSNumber>> = NSArray::new();
            let description = CATapDescription::initWithProcesses_andDeviceUID_withStream(
                CATapDescription::alloc(),
                &processes,
                &NSString::from_str(output_uid),
                0,
            );
            description.setMuteBehavior(CATapMuteBehavior::Unmuted);
            description.setName(&NSString::from_str("Drezimo"));
            description.setPrivate(true);
            description.setExclusive(true);
            description
        };
        let mut tap = 0;
        check(unsafe { AudioHardwareCreateProcessTap(Some(&description), &mut tap) })?;
        let mut made = Tap { tap, aggregate: 0 };

        let uid = format!(
            "{ID_PREFIX}{}.{}",
            std::process::id(),
            TAPS.fetch_add(1, Ordering::Relaxed)
        );
        let sub_tap = dictionary(&[
            (kAudioSubTapUIDKey, object(unsafe { description.UUID().UUIDString() })),
            (kAudioSubTapDriftCompensationKey, object(NSNumber::new_bool(true))),
        ]);
        let aggregate = dictionary(&[
            (kAudioAggregateDeviceNameKey, object(NSString::from_str("Drezimo"))),
            (kAudioAggregateDeviceUIDKey, object(NSString::from_str(&uid))),
            (
                kAudioAggregateDeviceTapListKey,
                object(NSArray::from_retained_slice(&[object(sub_tap)])),
            ),
            (kAudioAggregateDeviceTapAutoStartKey, object(NSNumber::new_bool(true))),
            (kAudioAggregateDeviceIsPrivateKey, object(NSNumber::new_bool(true))),
        ]);
        // NSDictionary and CFDictionary are the same object
        let aggregate = unsafe { &*(Retained::as_ptr(&aggregate).cast::<CFDictionary>()) };
        check(unsafe { AudioHardwareCreateAggregateDevice(aggregate, NonNull::from(&mut made.aggregate)) })?;

        let id = DeviceId::new(HostId::CoreAudio, &uid);
        let since = Instant::now();
        loop {
            if let Some(device) = host.device_by_id(&id) {
                return Ok((device, made));
            }
            if since.elapsed() > SHOWS_WITHIN {
                return Err("the computer's audio did not start".into());
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        unsafe {
            if self.aggregate != 0 {
                AudioHardwareDestroyAggregateDevice(self.aggregate);
            }
            AudioHardwareDestroyProcessTap(self.tap);
        }
    }
}

fn check(status: i32) -> Result<(), String> {
    match status {
        0 => Ok(()),
        status => Err(format!("Core Audio error {status}")),
    }
}

fn object<T: objc2::Message>(value: Retained<T>) -> Retained<AnyObject> {
    // SAFETY: every Objective-C object is an AnyObject
    unsafe { Retained::cast_unchecked(value) }
}

fn dictionary(pairs: &[(&CStr, Retained<AnyObject>)]) -> Retained<NSDictionary<NSString, AnyObject>> {
    let keys: Vec<Retained<NSString>> = pairs
        .iter()
        .map(|(key, _)| NSString::from_str(&key.to_string_lossy()))
        .collect();
    let keys: Vec<&NSString> = keys.iter().map(|key| &**key).collect();
    let values: Vec<&AnyObject> = pairs.iter().map(|(_, value)| &**value).collect();
    NSDictionary::from_slices(&keys, &values)
}
