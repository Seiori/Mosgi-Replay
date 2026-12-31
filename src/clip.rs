use crate::record::{
    TICKS_PER_SECOND,
    audio::RATE,
    file::{GOOD_SOUND, add_sound, bytes, sound_sample, sound_type},
    mix::Mix,
    new_attributes, prepare_thread,
};
use std::path::Path;
use windows::{
    Win32::{Media::MediaFoundation::*, System::Com::StructuredStorage::PROPVARIANT},
    core::{Error, GUID, HSTRING, Result},
};

const FURTHEST_EARLY: i64 = 4 * TICKS_PER_SECOND;
const STEP_BACK: i64 = TICKS_PER_SECOND / 2;
const TRIES: i64 = 8;

struct Track {
    reader: IMFSourceReader,
    source: u32,
    kind: IMFMediaType,
    next: Option<(i64, IMFSample)>,
}

impl Track {
    fn open(video: &Path, source: u32) -> Result<Self> {
        unsafe {
            let reader = MFCreateSourceReaderFromURL(&HSTRING::from(video), None)?;
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            reader.SetStreamSelection(source, true)?;
            let kind = reader.GetNativeMediaType(source, 0)?;
            reader.SetCurrentMediaType(source, None, &kind)?;
            Ok(Self {
                reader,
                source,
                kind,
                next: None,
            })
        }
    }

    fn go_to(&mut self, time: i64) -> Result<()> {
        for back in 0..TRIES {
            let wanted = (time - back * STEP_BACK).max(0);
            unsafe {
                self.reader
                    .SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from(wanted))?;
            }
            self.advance()?;
            if self
                .time()
                .is_none_or(|found| time - found <= FURTHEST_EARLY)
            {
                return Ok(());
            }
        }
        Err(Error::new(
            MF_E_INVALIDREQUEST,
            "that part of the video can't be found",
        ))
    }

    fn advance(&mut self) -> Result<()> {
        loop {
            let (mut flags, mut time, mut sample) = (0, 0, None);
            unsafe {
                self.reader.ReadSample(
                    self.source,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut time),
                    Some(&mut sample),
                )?;
            }
            let ended = flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0;
            if sample.is_some() || ended {
                self.next = sample.map(|sample| (time, sample));
                return Ok(());
            }
        }
    }

    fn copy_to(&self, writer: &IMFSinkWriter) -> Result<u32> {
        unsafe {
            let stream = writer.AddStream(&self.kind)?;
            writer.SetInputMediaType(stream, &self.kind, None)?;
            Ok(stream)
        }
    }

    fn skip_to(&mut self, time: i64) -> Result<()> {
        self.go_to(time - 2 * TICKS_PER_SECOND)?;
        while self.time().is_some_and(|found| found < time) {
            self.advance()?;
        }
        Ok(())
    }

    fn time(&self) -> Option<i64> {
        self.next.as_ref().map(|(time, _)| *time)
    }
}

fn sound_streams(video: &Path) -> Result<Vec<u32>> {
    unsafe {
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(video), None)?;
        let mut sounds = Vec::new();
        let mut picture = 0;
        for stream in 0.. {
            let Ok(kind) = reader.GetNativeMediaType(stream, 0) else {
                break;
            };
            if kind.GetGUID(&MF_MT_MAJOR_TYPE)? == MFMediaType_Audio {
                sounds.push(stream);
            } else {
                picture = stream;
            }
        }
        let backwards = picture > 0;
        if backwards {
            sounds.reverse();
        }
        Ok(sounds)
    }
}

pub fn copy_part(
    video: &Path,
    from: f64,
    to: f64,
    levels: Option<Vec<f32>>,
    clip: &Path,
) -> Result<f64> {
    prepare_thread();
    let ticks = |seconds: f64| (seconds * TICKS_PER_SECOND as f64) as i64;
    let (from, to) = (ticks(from), ticks(to));
    unsafe {
        let attributes = new_attributes()?;
        attributes.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
        attributes.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
        let writer = MFCreateSinkWriterFromURL(&HSTRING::from(clip), None, &attributes)?;

        let mut picture = Track::open(video, MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32)?;
        picture.go_to(from)?;
        let start = picture.time().unwrap_or(from);
        let picture_stream = picture.copy_to(&writer)?;
        let mut tracks = vec![picture];
        let mut mix = None;
        let mut sound_stream = 0;
        let sounds = sound_streams(video)?;
        if let Some(levels) = levels {
            let plain = sound_type(&MFAudioFormat_PCM)?;
            for stream in sounds.iter().skip(1).take(levels.len()) {
                let sound = Track::open(video, *stream)?;
                sound.reader.SetCurrentMediaType(*stream, None, &plain)?;
                tracks.push(sound);
            }
            sound_stream = add_sound(&writer, GOOD_SOUND)?;
            mix = Some(Mix::new(levels));
        } else if let Some(stream) = sounds.first() {
            let sound = Track::open(video, *stream)?;
            sound_stream = sound.copy_to(&writer)?;
            tracks.push(sound);
        }
        for sound in &mut tracks[1..] {
            sound.skip_to(start)?;
        }
        let write_mixed = |part: Option<(i64, Vec<i16>)>| match part {
            Some((at, samples)) => writer.WriteSample(sound_stream, &sound_sample(at, &samples)?),
            None => Ok(()),
        };
        writer.BeginWriting()?;
        while let Some((number, track)) = tracks
            .iter_mut()
            .enumerate()
            .filter(|(_, track)| track.time().is_some_and(|time| time < to))
            .min_by_key(|(_, track)| track.time())
        {
            if let Some((time, sample)) = track.next.take() {
                let time = time - start;
                match (number, &mut mix) {
                    (1.., Some(mix)) => {
                        let samples: Vec<i16> = bytes(&sample)?
                            .as_chunks()
                            .0
                            .iter()
                            .map(|sample| i16::from_le_bytes(*sample))
                            .collect();
                        let at = time * i64::from(RATE) / TICKS_PER_SECOND;
                        write_mixed(mix.add(number - 1, at, &samples))?;
                    }
                    _ => {
                        let stream = if number == 0 {
                            picture_stream
                        } else {
                            sound_stream
                        };
                        sample.SetSampleTime(time)?;
                        writer.WriteSample(stream, &sample)?;
                    }
                }
            }
            track.advance()?;
        }
        if let Some(mix) = &mut mix {
            write_mixed(mix.rest())?;
        }
        writer.Finalize()?;
        Ok(start as f64 / TICKS_PER_SECOND as f64)
    }
}
