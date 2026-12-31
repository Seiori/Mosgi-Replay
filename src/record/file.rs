use super::{
    Packet, TICKS_PER_SECOND, Video,
    audio::{CHANNELS, RATE},
    encoder::encoded_type,
    mix::Mix,
    new_attributes,
};
use std::{path::Path, sync::mpsc::Receiver};
use windows::{
    Win32::Media::MediaFoundation::*,
    core::{GUID, HSTRING, Result},
};

pub const GOOD_SOUND: u32 = 24_000;
const PROGRAM_SOUND: u32 = 16_000;

pub fn write(path: &Path, video: Video, sounds: usize, packets: &Receiver<Packet>) -> Result<()> {
    let mut waiting = Vec::new();
    let first = loop {
        match packets.recv() {
            Ok(Packet::Video(sample)) => break sample,
            Ok(packet) => waiting.push(packet),
            Err(_) => return Ok(()),
        }
    };
    unsafe {
        let attributes = new_attributes()?;
        attributes.SetGUID(
            &MF_TRANSCODE_CONTAINERTYPE,
            &MFTranscodeContainerType_FMPEG4,
        )?;
        attributes.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
        let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, &attributes)?;

        let kind = encoded_type(video)?;
        if let Some(header) = sequence_header(&bytes(&first.0)?) {
            kind.SetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &header)?;
        }
        let video_stream = writer.AddStream(&kind)?;
        writer.SetInputMediaType(video_stream, &kind, None)?;
        let mixed = add_sound(&writer, GOOD_SOUND)?;
        let mut mix = Mix::new(vec![1.; sounds]);
        let streams = (0..sounds)
            .map(|track| {
                add_sound(
                    &writer,
                    if track == 0 {
                        GOOD_SOUND
                    } else {
                        PROGRAM_SOUND
                    },
                )
            })
            .collect::<Result<Vec<_>>>()?;
        writer.BeginWriting()?;
        let mut write = |packet: Packet| match packet {
            Packet::Video(sample) => writer.WriteSample(video_stream, &sample.0),
            Packet::Sound { track, at, samples } => {
                if let Some((at, together)) = mix.add(track, at, &samples) {
                    writer.WriteSample(mixed, &sound_sample(at, &together)?)?;
                }
                writer.WriteSample(streams[track], &sound_sample(at, &samples)?)
            }
        };
        write(Packet::Video(first))?;
        for packet in waiting {
            write(packet)?;
        }
        for packet in packets {
            write(packet)?;
        }
        if let Some((at, together)) = mix.rest() {
            writer.WriteSample(mixed, &sound_sample(at, &together)?)?;
        }
        writer.Finalize()
    }
}

pub fn add_sound(writer: &IMFSinkWriter, bytes_per_second: u32) -> Result<u32> {
    unsafe {
        let kind = sound_type(&MFAudioFormat_AAC)?;
        kind.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, bytes_per_second)?;
        let stream = writer.AddStream(&kind)?;
        writer.SetInputMediaType(stream, &sound_type(&MFAudioFormat_PCM)?, None)?;
        Ok(stream)
    }
}

pub fn sound_type(subtype: &GUID) -> Result<IMFMediaType> {
    unsafe {
        let kind = MFCreateMediaType()?;
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        kind.SetGUID(&MF_MT_SUBTYPE, subtype)?;
        kind.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)?;
        kind.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, u32::from(CHANNELS))?;
        kind.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        if *subtype == MFAudioFormat_PCM {
            let frame = u32::from(CHANNELS) * 2;
            kind.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, frame)?;
            kind.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, RATE * frame)?;
        }
        Ok(kind)
    }
}

pub fn sound_sample(at: i64, samples: &[i16]) -> Result<IMFSample> {
    unsafe {
        let length = size_of_val(samples);
        let buffer = MFCreateMemoryBuffer(length as u32)?;
        let mut data = std::ptr::null_mut();
        buffer.Lock(&mut data, None, None)?;
        std::ptr::copy_nonoverlapping(samples.as_ptr().cast::<u8>(), data, length);
        buffer.Unlock()?;
        buffer.SetCurrentLength(length as u32)?;
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buffer)?;
        let frames = samples.len() as i64 / i64::from(CHANNELS);
        sample.SetSampleTime(at * TICKS_PER_SECOND / i64::from(RATE))?;
        sample.SetSampleDuration(frames * TICKS_PER_SECOND / i64::from(RATE))?;
        Ok(sample)
    }
}

pub fn bytes(sample: &IMFSample) -> Result<Vec<u8>> {
    unsafe {
        let buffer = sample.ConvertToContiguousBuffer()?;
        let mut data = std::ptr::null_mut();
        let mut length = 0;
        buffer.Lock(&mut data, None, Some(&mut length))?;
        let bytes = std::slice::from_raw_parts(data, length as usize).to_vec();
        buffer.Unlock()?;
        Ok(bytes)
    }
}

fn sequence_header(stream: &[u8]) -> Option<Vec<u8>> {
    const SEQUENCE: u8 = 7;
    const PICTURE: u8 = 8;
    let starts: Vec<usize> = stream
        .windows(3)
        .enumerate()
        .filter(|(_, window)| *window == [0, 0, 1])
        .map(|(index, _)| index + 3)
        .collect();
    let mut header = Vec::new();
    for (index, start) in starts.iter().enumerate() {
        let end = starts.get(index + 1).map_or(stream.len(), |next| next - 3);
        let unit = &stream[*start..end];
        if matches!(
            unit.first().map(|byte| byte & 0x1f),
            Some(SEQUENCE | PICTURE)
        ) {
            let length = unit
                .iter()
                .rposition(|byte| *byte != 0)
                .map_or(0, |last| last + 1);
            header.extend([0, 0, 0, 1]);
            header.extend(&unit[..length]);
        }
    }
    (!header.is_empty()).then_some(header)
}
