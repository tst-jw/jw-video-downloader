mod engine;
use std::{ffi::{CStr,c_char},fs::{self,File},io::{Read,BufReader},path::Path,sync::{Arc,OnceLock,atomic::{AtomicBool,Ordering}},panic::{catch_unwind,AssertUnwindSafe}};
static CANCEL: OnceLock<Arc<AtomicBool>> = OnceLock::new();
static BUSY: AtomicBool = AtomicBool::new(false);
fn cancel() -> &'static Arc<AtomicBool> { CANCEL.get_or_init(|| Arc::new(AtomicBool::new(false))) }
#[no_mangle] pub extern "C" fn jwvd_whisper_cancel(){cancel().store(true,Ordering::Relaxed);}
#[no_mangle] pub extern "C" fn jwvd_whisper_reset(){if !BUSY.load(Ordering::Acquire){cancel().store(false,Ordering::Relaxed);}}
unsafe fn string<'a>(p:*const c_char)->Result<&'a str,()> {
    if p.is_null(){return Err(())}
    unsafe { CStr::from_ptr(p).to_str().map_err(|_|()) }
}
#[no_mangle] pub unsafe extern "C" fn jwvd_whisper_run(model:*const c_char,pcm:*const c_char,out:*const c_char,lang:*const c_char,threads:i32)->i32 {
    if BUSY.swap(true,Ordering::AcqRel){return -5}
    let result=catch_unwind(AssertUnwindSafe(||->Result<(),i32>{
        let model=unsafe{string(model)}.map_err(|_|-1)?;
        let pcm=unsafe{string(pcm)}.map_err(|_|-1)?;
        let out=unsafe{string(out)}.map_err(|_|-1)?;
        let lang=unsafe{string(lang)}.map_err(|_|-1)?;
        let f=File::open(pcm).map_err(|_|-2)?;
        let len=f.metadata().map_err(|_|-2)?.len();
        if len==0 || len%4!=0 || len>4*16000*1800 {return Err(-2)}
        let mut f=BufReader::new(f);
        let mut samples=Vec::with_capacity((len/4) as usize);let mut buf=[0u8;4];
        for i in 0..len/4 {
            f.read_exact(&mut buf).map_err(|_|-2)?;
            let v=f32::from_le_bytes(buf);if !v.is_finite(){return Err(-2)}samples.push(v.clamp(-1.0,1.0));
            if i%4096==0&&cancel().load(Ordering::Relaxed){return Err(-4)}
        }
        let engine=engine::Engine::load(Path::new(model)).map_err(|_|-3)?;
        let cues=engine.transcribe(&samples,engine::language(lang),"",threads.clamp(1,4) as usize,cancel().clone(),|_|{}).map_err(|_|if cancel().load(Ordering::Relaxed){-4}else{-3})?;
        if cancel().load(Ordering::Relaxed){return Err(-4)}
        fs::write(out,engine::to_srt(&cues)).map_err(|_|-2)?;Ok(())
    }));
    BUSY.store(false,Ordering::Release);
    match result {Ok(Ok(()))=>0,Ok(Err(e))=>e,Err(_)=>-6}
}
