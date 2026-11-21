// Online play link: a direct WebRTC data channel between two Cartridge Shelf players.
// No server of ours is involved. The two players swap an invite code and a reply code
// (paste them over Discord, WhatsApp...). A public STUN server is only asked "what is my
// public address?" so the two PCs can find each other through their routers.

const ICE = [{ urls: ['stun:stun.l.google.com:19302', 'stun:stun.cloudflare.com:3478'] }];
const PREFIX = 'CSHELF1-';

async function pack(obj) {
  const bytes = new TextEncoder().encode(JSON.stringify(obj));
  const gz = new Uint8Array(await new Response(new Blob([bytes]).stream().pipeThrough(new CompressionStream('deflate-raw'))).arrayBuffer());
  let s = '';
  for (const b of gz) s += String.fromCharCode(b);
  return PREFIX + btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}
async function unpack(code) {
  const clean = String(code || '').replace(/\s+/g, '');
  if (!clean.startsWith(PREFIX)) throw new Error('That is not a Cartridge Shelf code');
  const b64 = clean.slice(PREFIX.length).replace(/-/g, '+').replace(/_/g, '/');
  let bin;
  try { bin = atob(b64 + '==='.slice((b64.length + 3) % 4)); } catch { throw new Error('The code is incomplete. Copy all of it.'); }
  const bytes = Uint8Array.from(bin, (c) => c.charCodeAt(0));
  try {
    const out = await new Response(new Blob([bytes]).stream().pipeThrough(new DecompressionStream('deflate-raw'))).arrayBuffer();
    return JSON.parse(new TextDecoder().decode(out));
  } catch { throw new Error('The code is damaged or incomplete. Copy all of it.'); }
}

function gathered(pc, ms = 5000) {
  return new Promise((res) => {
    if (pc.iceGatheringState === 'complete') return res();
    const done = () => { if (pc.iceGatheringState === 'complete') res(); };
    pc.addEventListener('icegatheringstatechange', done);
    setTimeout(res, ms); // use whatever addresses were found by then
  });
}

export class NetLink {
  /** @param {{ onJson: (m:any)=>void, onBinary: (b:ArrayBuffer)=>void, onOpen: ()=>void, onClose: ()=>void }} h */
  constructor(h) {
    this.h = h;
    this.pc = new RTCPeerConnection({ iceServers: ICE });
    this.dc = null;
    this.open = false;
    this.closed = false;
    this.pc.addEventListener('connectionstatechange', () => {
      if (['failed', 'closed'].includes(this.pc.connectionState)) this.close();
    });
  }
  wire(dc) {
    this.dc = dc;
    dc.binaryType = 'arraybuffer';
    dc.bufferedAmountLowThreshold = 256 * 1024;
    dc.onopen = () => { this.open = true; this.h.onOpen(); };
    dc.onclose = () => this.close();
    dc.onmessage = (e) => {
      if (typeof e.data === 'string') { try { this.h.onJson(JSON.parse(e.data)); } catch { /* bad message */ } }
      else this.h.onBinary(e.data);
    };
  }
  /** Host: make the invite code. */
  async invite(meta) {
    this.wire(this.pc.createDataChannel('cartridge', { ordered: true }));
    await this.pc.setLocalDescription(await this.pc.createOffer());
    await gathered(this.pc);
    return pack({ k: 'invite', sdp: this.pc.localDescription.sdp, ...meta });
  }
  /** Host: use the friend's reply code. */
  async accept(code) {
    const m = await unpack(code);
    if (m.k !== 'reply') throw new Error(m.k === 'invite' ? 'That is your own invite. Paste your friend\'s reply code.' : 'That is not a reply code');
    await this.pc.setRemoteDescription({ type: 'answer', sdp: m.sdp });
    return m;
  }
  /** Guest: read an invite, make the reply code. */
  async reply(code, meta) {
    const m = await unpack(code);
    if (m.k !== 'invite') throw new Error('That is not an invite code. Ask your friend to host and send theirs.');
    this.pc.addEventListener('datachannel', (e) => this.wire(e.channel));
    await this.pc.setRemoteDescription({ type: 'offer', sdp: m.sdp });
    await this.pc.setLocalDescription(await this.pc.createAnswer());
    await gathered(this.pc);
    return { invite: m, code: await pack({ k: 'reply', sdp: this.pc.localDescription.sdp, ...meta }) };
  }
  send(obj) { if (this.open) try { this.dc.send(JSON.stringify(obj)); } catch { /* closing */ } }
  sendBinary(buf) { if (this.open) try { this.dc.send(buf); } catch { /* closing */ } }
  /** Wait until the send buffer has room (for large transfers). */
  drain() {
    if (!this.open || this.dc.bufferedAmount < 1024 * 1024) return Promise.resolve();
    return new Promise((res) => {
      const f = () => { this.dc.removeEventListener('bufferedamountlow', f); res(); };
      this.dc.addEventListener('bufferedamountlow', f);
      setTimeout(f, 3000);
    });
  }
  close() {
    if (this.closed) return;
    this.closed = true;
    const was = this.open;
    this.open = false;
    try { this.dc?.close(); } catch { /* ignore */ }
    try { this.pc.close(); } catch { /* ignore */ }
    if (was) this.h.onClose(); else this.h.onFail?.();
  }
}
