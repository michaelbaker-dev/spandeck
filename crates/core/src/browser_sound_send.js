// spandeck's extension for a browser pane's sound (core/browser.rs, "sound";
// DECISIONS.md, "Sound in a browser pane"). This page is opened by the
// station's browser service, one for a pane a deck listens to, and is told
// what to do by it alone (over the browser's own pipe): capture that pane's
// tab, and send its picture and sound to the deck as one stream.
//
// It ends by itself when the deck is gone, so that nothing is captured or
// sent for nobody.

let stream = null, pc = null;

// `target`: the pane's tab, by the name the service knows it by. The
// picture is `width` by `height` dots, each held back `hold` ms: the sound
// Chrome captures of a tab comes that much after its picture.
async function spandeckStart(target, width, height, hold) {
  const tab = (await chrome.debugger.getTargets()).find(t => t.id === target);
  if (!tab || tab.tabId === undefined) throw new Error('the pane\'s tab was not found');
  const id = await chrome.tabCapture.getMediaStreamId({ targetTabId: tab.tabId });
  const from = { chromeMediaSource: 'tab', chromeMediaSourceId: id };
  const got = await navigator.mediaDevices.getUserMedia({
    audio: { mandatory: from },
    video: { mandatory: { ...from, maxFrameRate: 30, minWidth: width, maxWidth: width, minHeight: height, maxHeight: height } },
  });
  const captured = got.getVideoTracks()[0];
  let video = captured;
  if (hold > 0 && self.MediaStreamTrackProcessor && self.MediaStreamTrackGenerator) {
    const frames = new MediaStreamTrackProcessor({ track: captured }).readable.getReader();
    const held = new MediaStreamTrackGenerator({ kind: 'video' }), out = held.writable.getWriter();
    // Chrome captures a picture when the page changes, and a page that is
    // still gives none: a deck that came to it then would see nothing. So
    // the last picture is sent again, twice a second, while no new one comes.
    let last = null, stamp = 0, sent = 0;
    const write = (f) => { sent = Date.now(); stamp = Math.max(stamp + 1, f.timestamp || 0); out.write(f).catch(() => f.close()); };
    (async () => {
      for (;;) {
        const { value, done } = await frames.read();
        if (done) break;
        if (last) last.close();
        last = value.clone();
        setTimeout(() => write(value), hold);
      }
    })();
    setInterval(() => {
      if (!last || Date.now() - sent < 450) return;
      try { write(new VideoFrame(last, { timestamp: stamp + 33000 })); } catch (e) {}
    }, 250);
    video = held;
  }
  // A page is mostly words: kept sharp before kept smooth.
  video.contentHint = 'detail';
  stream = new MediaStream([...got.getAudioTracks(), video]);
  captured.addEventListener('ended', () => window.close());
  return 'ok';
}

// The deck's half of the connection comes in, the station's goes back,
// with every place this Chrome listens at already in it.
async function spandeckAnswer(offer) {
  if (pc) pc.close();
  const mine = pc = new RTCPeerConnection();
  for (const t of stream.getTracks()) mine.addTrack(t, stream);
  let met = false;
  mine.addEventListener('connectionstatechange', () => {
    if (pc !== mine) return;
    if (mine.connectionState === 'connected') met = true;
    if (mine.connectionState === 'failed' || mine.connectionState === 'closed') window.close();
    // A deck that went to sleep comes back within moments, or not at all.
    if (mine.connectionState === 'disconnected') setTimeout(() => { if (pc === mine && mine.connectionState !== 'connected') window.close(); }, 15000);
  });
  setTimeout(() => { if (pc === mine && !met) window.close(); }, 30000);
  await mine.setRemoteDescription({ type: 'offer', sdp: offer });
  await mine.setLocalDescription(await mine.createAnswer());
  for (const s of mine.getSenders()) {
    if (!s.track || s.track.kind !== 'video') continue;
    const p = s.getParameters();
    if (p.encodings && p.encodings[0]) { p.encodings[0].maxBitrate = 12000000; p.degradationPreference = 'maintain-resolution'; }
    await s.setParameters(p).catch(() => {});
  }
  await new Promise((done) => {
    if (mine.iceGatheringState === 'complete') return done();
    mine.addEventListener('icegatheringstatechange', () => { if (mine.iceGatheringState === 'complete') done(); });
    setTimeout(done, 3000);
  });
  return mine.localDescription.sdp;
}
