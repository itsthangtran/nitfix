//! Playback commands for one app, for players that cannot be scripted.

use crate::{main_thread, private};
use anyhow::{Result, bail};
use block2::{DynBlock, RcBlock};
use dispatch2::DispatchQueue;
use objc2_core_foundation::{CFArray, CFDictionary, CFString};
use std::{
    ffi::{CStr, c_void},
    ptr,
    sync::mpsc,
    time::Duration,
};

const LIBRARY: &CStr = c"/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote";
const TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    PlayPause = 2,
    Next = 4,
    Previous = 5,
}

type Done = DynBlock<dyn Fn(u32, *const CFArray)>;
type SendToApp = unsafe extern "C" fn(
    command: u32,
    options: *const CFDictionary,
    origin: *const c_void,
    bundle: &CFString,
    app_options: u32,
    queue: &DispatchQueue,
    done: &Done,
) -> bool;

/// Waits for the app to take the command, so call it from a worker thread.
pub fn send(command: Command, bundle: &str) -> Result<()> {
    let symbol = private::symbol(Some(LIBRARY), c"MRMediaRemoteSendCommandToApp")?;
    let send = unsafe { std::mem::transmute::<ptr::NonNull<c_void>, SendToApp>(symbol) };
    let (tx, rx) = mpsc::channel();
    let done = RcBlock::new(move |error: u32, _: *const CFArray| {
        let _ = tx.send(error);
    });
    let queue = DispatchQueue::new("io.github.itsthangtran.nitfix.media", None);
    let sent = unsafe { send(command as u32, ptr::null(), ptr::null(), &CFString::from_str(bundle), 0, &queue, &done) };
    if !sent {
        bail!("{bundle} did not accept the command");
    }
    match main_thread::wait(&rx, TIMEOUT) {
        Some(0) => Ok(()),
        Some(error) => bail!("{bundle} did not accept the command ({error})"),
        None => bail!("{bundle} did not answer"),
    }
}
