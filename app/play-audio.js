// Audio output for the built-in cores: a small ring buffer fed by the player page.
class RingPlayer extends AudioWorkletProcessor {
  constructor() {
    super();
    this.buf = new Float32Array(48000 * 2); // one second of stereo
    this.read = 0;
    this.write = 0;
    this.port.onmessage = (e) => {
      const d = e.data;
      if (d === 'clear') { this.read = this.write = 0; return; }
      const n = this.buf.length;
      for (let i = 0; i < d.length; i++) {
        this.buf[this.write] = d[i];
        this.write = (this.write + 1) % n;
      }
      // keep latency low: if more than ~120 ms is queued, skip ahead
      const queued = (this.write - this.read + n) % n;
      if (queued > 48000 * 2 * 0.12) this.read = (this.write - Math.floor(48000 * 2 * 0.06) + n) % n & ~1;
    };
  }
  process(_inputs, outputs) {
    const [l, r] = outputs[0];
    const n = this.buf.length;
    for (let i = 0; i < l.length; i++) {
      if (this.read === this.write) { l[i] = 0; if (r) r[i] = 0; continue; }
      l[i] = this.buf[this.read];
      if (r) r[i] = this.buf[this.read + 1];
      this.read = (this.read + 2) % n;
    }
    return true;
  }
}
registerProcessor('ring-player', RingPlayer);
