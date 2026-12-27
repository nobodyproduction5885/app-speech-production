//! Narrow RIFF PCM inspection and explicit 48 kHz PCM16 derivatives.
//! The original is never rewritten. Device playback never supplies delivery bytes.
use crate::{error::{error, require, Result}, model::AudioInfo, util};
use std::{fs::File, io::{Read, Seek, SeekFrom}, path::Path};
use rubato::{FftFixedInOut, Resampler};
pub const MAX_AUDIO_BYTES:u64=256*1024*1024;
pub const MAX_SECONDS:u64=300;

fn u16le(b:&[u8])->u16 {u16::from_le_bytes([b[0],b[1]])}
fn u32le(b:&[u8])->u32 {u32::from_le_bytes([b[0],b[1],b[2],b[3]])}

fn header(path:&Path)->Result<(u16,u32,u16,u64)> {
    util::no_links(path)?; let mut f=File::open(path)?; let bytes=f.metadata()?.len();
    require((44..=MAX_AUDIO_BYTES).contains(&bytes),"INVALID_WAV","WAV length is outside supported limits.")?;
    let mut h=[0;12]; f.read_exact(&mut h)?;
    require(&h[0..4]==b"RIFF" && &h[8..12]==b"WAVE" && u32le(&h[4..8]) as u64+8==bytes,"INVALID_WAV","Expected a complete RIFF/WAVE container without trailing bytes.")?;
    let mut format=None; let mut data=None; let mut offset=12u64;
    while offset<bytes {
        require(bytes-offset>=8,"INVALID_WAV","Truncated WAV chunk header.")?;
        let mut c=[0;8];f.read_exact(&mut c)?;let n=u32le(&c[4..8]) as u64;
        let end=offset.checked_add(8).and_then(|x|x.checked_add(n)).and_then(|x|x.checked_add(n%2)).ok_or_else(||error("INVALID_WAV","WAV chunk overflow."))?;
        require(end<=bytes,"INVALID_WAV","WAV chunk runs outside container.")?;
        if &c[0..4]==b"fmt " {
            require(format.is_none()&&(n==16||n==18||n==40),"UNSUPPORTED","Only one bounded PCM fmt chunk is supported.")?;
            let mut v=vec![0;n as usize];f.read_exact(&mut v)?;
            let tag=u16le(&v[..2]);
            require(tag==1||tag==65534,"UNSUPPORTED","Only signed PCM16/24 recordings are supported; convert compressed/float sources explicitly.")?;
            let channels=u16le(&v[2..4]);let rate=u32le(&v[4..8]);let align=u16le(&v[12..14]);let bits=u16le(&v[14..16]);
            require((channels==1||channels==2)&&(bits==16||bits==24)&&(16000..=96000).contains(&rate),"UNSUPPORTED","Supported WAV: PCM16/24, mono/stereo, 16–96 kHz.")?;
            require(align==channels*(bits/8)&&u32le(&v[8..12])==rate*u32::from(align),"INVALID_WAV","Inconsistent PCM rate or block alignment.")?;
            if tag==65534 {
                require(n==40&&u16le(&v[16..18])==22&&u16le(&v[18..20])==bits,"UNSUPPORTED","Ambiguous extended PCM layout.")?;
                let pcm_guid:[u8;16]=[1,0,0,0,0,0,16,0,128,0,0,170,0,56,155,113];
                require(v[24..40]==pcm_guid,"UNSUPPORTED","Only the PCM subtype is accepted.")?;
                let mask=u32le(&v[20..24]);
                require((channels==1&&[0,1,4].contains(&mask))||(channels==2&&[0,3].contains(&mask)),"UNSUPPORTED","Unsupported channel mask.")?;
            } else {
                require(n==16||n==18,"UNSUPPORTED","Unexpected plain PCM format length.")?;
                if n==18 {require(u16le(&v[16..18])==0,"INVALID_WAV","Unexpected PCM extension.")?;}
            }
            format=Some((channels,rate,bits,align));
        } else if &c[0..4]==b"data" {
            require(data.is_none()&&n>0,"INVALID_WAV","Exactly one nonempty PCM data chunk is required.")?;data=Some(n);
        }
        offset=end;f.seek(SeekFrom::Start(end))?;
    }
    let (channels,rate,bits,align)=format.ok_or_else(||error("INVALID_WAV","Missing PCM format."))?;
    let n=data.ok_or_else(||error("INVALID_WAV","Missing PCM samples."))?;
    require(n%u64::from(align)==0,"INVALID_WAV","PCM samples are truncated.")?;
    let frames=n/u64::from(align);
    require(frames<=u64::from(rate)*MAX_SECONDS,"LIMIT_EXCEEDED","A take may contain at most five minutes of audio.")?;
    Ok((channels,rate,bits,frames))
}

pub fn inspect(path:&Path)->Result<AudioInfo> {
    let (channels,rate,bits,frames)=header(path)?;
    let before=util::hash_file(path,MAX_AUDIO_BYTES)?;
    let mut reader=hound::WavReader::open(path)?;let scale=2_f64.powi(i32::from(bits)-1);
    let mut peak=0_f64;let mut sum=0_f64;let mut count=0u64;
    for s in reader.samples::<i32>() {let v=f64::from(s?)/scale;peak=peak.max(v.abs());sum+=v*v;count+=1;}
    require(count==frames*u64::from(channels),"INVALID_WAV","Decoded sample count does not match the WAV container.")?;
    let after=util::hash_file(path,MAX_AUDIO_BYTES)?;require(before==after,"INPUT_CHANGED","Audio changed during inspection.")?;
    Ok(AudioInfo{relative_path:String::new(),sha256:after.0,bytes:after.1,frames,sample_rate:rate,channels,bits_per_sample:bits,sample_format:"pcm_signed".into(),duration_seconds:frames as f64/f64::from(rate),peak,rms:(sum/count as f64).sqrt(),silent:peak==0.0})
}

pub fn convert_pcm16_48k(source:&Path,dest:&Path)->Result<AudioInfo> {
    require(!dest.exists(),"DESTINATION_EXISTS","Audio output already exists.")?;
    let input=inspect(source)?;
    let spec=hound::WavSpec{channels:input.channels,sample_rate:48000,bits_per_sample:16,sample_format:hound::SampleFormat::Int};
    let file=std::fs::OpenOptions::new().write(true).create_new(true).open(dest)?;
    let mut writer=hound::WavWriter::new(file,spec)?;
    let mut reader=hound::WavReader::open(source)?;let scale=2_f64.powi(i32::from(input.bits_per_sample)-1);
    let quantize=|v:f64|->Result<i16>{
        require(v.is_finite()&&v.abs()<=1.00000001,"AUDIO_CLIPPING","Resampling would clip. Adjust the source or choose original-format export; no automatic normalization was applied.")?;
        Ok((v*32768.0).round().clamp(-32768.0,32767.0) as i16)
    };
    if input.sample_rate==48000 {
        for sample in reader.samples::<i32>() {writer.write_sample(quantize(f64::from(sample?)/scale)?)?;}
    } else {
        let channels=usize::from(input.channels);
        let mut resampler=FftFixedInOut::<f64>::new(input.sample_rate as usize,48000,1024,channels).map_err(|_|error("AUDIO_CONVERSION","Unable to create the pinned resampler."))?;
        let target=(input.frames*48000+u64::from(input.sample_rate)/2)/u64::from(input.sample_rate);
        let mut discard=resampler.output_delay();let mut written=0u64;let mut source_frames=0u64;
        let mut samples=reader.samples::<i32>();
        while written<target {
            let needed=resampler.input_frames_next();let mut block=vec![vec![0.0;needed];channels];
            for i in 0..needed {
                if source_frames<input.frames {
                    for channel in block.iter_mut() {let sample=samples.next().ok_or_else(||error("INVALID_WAV","Unexpected end of input."))??;channel[i]=f64::from(sample)/scale;}
                    source_frames+=1;
                }
            }
            let out=resampler.process(&block,None).map_err(|_|error("AUDIO_CONVERSION","Resampling failed."))?;
            for i in 0..out[0].len() {
                if discard>0 {discard-=1;continue;}
                if written>=target {break;}
                for channel in &out {writer.write_sample(quantize(channel[i])?)?;}
                written+=1;
            }
        }
    }
    writer.finalize()?;std::fs::OpenOptions::new().write(true).open(dest)?.sync_all()?;
    let output=inspect(dest)?;
    let after=util::hash_file(source,MAX_AUDIO_BYTES)?;
    require(after.0==input.sha256,"INPUT_CHANGED","Original audio changed during conversion.")?;
    Ok(output)
}

pub fn peaks(path:&Path,buckets:usize)->Result<Vec<f32>> {
    let info=inspect(path)?;require((1..=2048).contains(&buckets),"INVALID_INPUT","Invalid waveform bucket count.")?;
    let mut result=vec![0_f32;buckets];let mut reader=hound::WavReader::open(path)?;
    let scale=2_f64.powi(i32::from(info.bits_per_sample)-1);let total=info.frames*u64::from(info.channels);
    for (i,s) in reader.samples::<i32>().enumerate() {let index=((i as u64*buckets as u64)/total).min(buckets as u64-1) as usize;result[index]=result[index].max((f64::from(s?).abs()/scale) as f32);}
    Ok(result)
}
