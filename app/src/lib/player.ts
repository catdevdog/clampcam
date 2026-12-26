/** 폰이 보낸 H.264를 캔버스에 그림. */
import { closePreview, openPreview, seen } from './backend';

const CONFIG = 0;
const KEY = 1;
/** 처리한 프레임을 이만큼 모아서 알림. */
const REPORT = 10;

export class Player {
  #canvas: HTMLCanvasElement;
  #onState: (state: 'waiting' | 'playing' | 'failed') => void;
  #decoder: VideoDecoder | null = null;
  #config = new Uint8Array();
  #ready = false;
  #count = 0;
  #handled = 0;
  #failures = 0;
  #next: VideoFrame | null = null;
  #retry = 0;
  /** 닫은 뒤에 늦게 온 것을 무시함. */
  #turn = 0;

  constructor(canvas: HTMLCanvasElement, onState: (state: 'waiting' | 'playing' | 'failed') => void) {
    this.#canvas = canvas;
    this.#onState = onState;
  }

  open() {
    this.close();
    if (typeof VideoDecoder === 'undefined') return this.#onState('failed');
    const turn = this.#turn;
    this.#onState('waiting');
    void openPreview((packet) => {
      if (turn === this.#turn) this.#push(new Uint8Array(packet));
    });
  }

  close() {
    this.#turn++;
    clearTimeout(this.#retry);
    if (this.#decoder && this.#decoder.state !== 'closed') this.#decoder.close();
    this.#decoder = null;
    this.#ready = false;
    this.#handled = 0;
    this.#next?.close();
    this.#next = null;
    void closePreview();
  }

  #push(packet: Uint8Array) {
    const data = packet.subarray(1);
    if (packet[0] === CONFIG) {
      this.#config = data.slice();
      this.#configure();
      return;
    }
    const key = packet[0] === KEY;
    if (!this.#decoder || (!this.#ready && !key)) return this.#report();
    this.#ready = true;
    // 설정을 따로 주지 않으면 키프레임마다 앞에 붙어 있어야 함.
    const bytes = key ? join(this.#config, data) : data;
    const chunk = new EncodedVideoChunk({ type: key ? 'key' : 'delta', timestamp: this.#count++ * 1000, data: bytes });
    try {
      this.#decoder.decode(chunk);
    } catch {
      this.#fail();
    }
  }

  #configure() {
    const codec = codecOf(this.#config);
    if (!codec) return;
    if (this.#decoder && this.#decoder.state !== 'closed') this.#decoder.close();
    this.#ready = false;
    const decoder = new VideoDecoder({
      output: (frame) => {
        this.#failures = 0;
        this.#report();
        this.#show(frame);
      },
      error: () => {
        if (decoder === this.#decoder) this.#fail();
      },
    });
    this.#decoder = decoder;
    decoder.configure({ codec, optimizeForLatency: true });
  }

  /** 화면을 새로 그릴 때마다 마지막 프레임 하나만 그림. */
  #show(frame: VideoFrame) {
    if (this.#next) this.#next.close();
    else requestAnimationFrame(() => this.#paint());
    this.#next = frame;
  }

  #paint() {
    const frame = this.#next;
    this.#next = null;
    if (!frame) return;
    const { displayWidth: width, displayHeight: height } = frame;
    if (this.#canvas.width !== width || this.#canvas.height !== height) {
      this.#canvas.width = width;
      this.#canvas.height = height;
    }
    this.#canvas.getContext('2d', { alpha: false })?.drawImage(frame, 0, 0);
    frame.close();
    this.#onState('playing');
  }

  #report() {
    if (++this.#handled >= REPORT) {
      void seen(this.#handled);
      this.#handled = 0;
    }
  }

  #fail() {
    this.close();
    if (++this.#failures > 3) return this.#onState('failed');
    this.#onState('waiting');
    this.#retry = window.setTimeout(() => this.open(), 1000);
  }
}

function join(a: Uint8Array, b: Uint8Array) {
  const both = new Uint8Array(a.length + b.length);
  both.set(a);
  both.set(b, a.length);
  return both;
}

/** SPS에 적힌 프로파일과 레벨. */
function codecOf(config: Uint8Array) {
  for (let i = 0; i + 6 < config.length; i++) {
    if (config[i] === 0 && config[i + 1] === 0 && config[i + 2] === 1 && (config[i + 3]! & 0x1f) === 7) {
      const hex = [...config.subarray(i + 4, i + 7)].map((b) => b.toString(16).padStart(2, '0'));
      return `avc1.${hex.join('')}`;
    }
  }
  return null;
}
