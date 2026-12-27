// 시험용 Rust 쪽. 브라우저에서 화면만 확인할 때 페이지보다 먼저 실행함.
(() => {
  const callbacks = new Map();
  const channels = {};
  const sent = {};
  let last = 0;
  window.calls = [];
  /** 명령별 답. 함수면 불러서 씀. */
  window.answers = {};
  /** 채널로 메시지를 보냄. */
  window.push = (name, message) => {
    const id = channels[name];
    if (id !== undefined) callbacks.get(id)({ index: sent[id]++, message });
  };
  window.__TAURI_INTERNALS__ = {
    transformCallback(callback) {
      callbacks.set(++last, callback);
      return last;
    },
    unregisterCallback: (id) => callbacks.delete(id),
    async invoke(command, args) {
      window.calls.push({ command, args: JSON.parse(JSON.stringify(args ?? {})) });
      if (args?.channel) {
        channels[command] = args.channel.id;
        sent[args.channel.id] = 0;
      }
      const answer = window.answers[command];
      return typeof answer === 'function' ? answer(args) : (answer ?? null);
    },
  };

  // 시험용 Chromium에는 H.264가 없으므로 정해진 그림을 내보냄. 실제 재생은 Windows 앱 시험에서 확인함.
  const scene = new OffscreenCanvas(1280, 720);
  const c = scene.getContext('2d');
  const box = (color, ...r) => ((c.fillStyle = color), c.fillRect(...r));
  const oval = (color, x, y, rx, ry) => {
    c.fillStyle = color;
    c.beginPath();
    c.ellipse(x, y, rx, ry, 0, 0, 7);
    c.fill();
  };
  box('#b9c4c2', 0, 0, 1280, 720);
  box('#8a9a99', 0, 0, 340, 720);
  box('#e8e4d8', 60, 90, 210, 300);
  box('#6d5a45', 0, 610, 1280, 110);
  box('#3f5a4a', 1040, 300, 90, 310);
  oval('#4d7a5c', 1085, 270, 110, 150);
  oval('#d8a13e', 640, 720, 300, 250);
  oval('#2b211f', 640, 300, 150, 175);
  oval('#ebb592', 640, 340, 115, 145);
  oval('#2b211f', 640, 228, 126, 52);
  window.VideoDecoder = class {
    state = 'unconfigured';
    constructor({ output }) {
      this.output = output;
    }
    configure({ codec }) {
      window.codec = codec;
      this.state = 'configured';
    }
    decode(chunk) {
      this.output(new VideoFrame(scene, { timestamp: chunk.timestamp }));
    }
    close() {
      this.state = 'closed';
    }
  };
})();
