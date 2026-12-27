/** Rust 쪽과 주고받는 것. 모양은 `src-tauri/src/view.rs`와 같음. */
import { Channel, invoke } from '@tauri-apps/api/core';

export type Lens = {
  id: string;
  facing: string;
  zoom_min: number;
  zoom_max: number;
  max_fps: number;
  torch: boolean;
  ev_min: number;
  ev_max: number;
  focus_lock: boolean;
  wb_lock: boolean;
};

export type Controls = { zoom: number; ev: number; focus_lock: boolean; wb_lock: boolean; torch: boolean };
export type Streaming = Controls & { lens: string; width: number; height: number; fps: number };

export type CameraState =
  | 'checking'
  | 'missing'
  | 'outdated'
  | 'installing'
  | 'ready'
  | 'denied'
  | 'taken'
  | 'incomplete'
  | 'unsupported'
  | { failed: string };

export type Issue = {
  code: string;
  phone: string | null;
  detail: string | null;
  devices: { serial: string; name: string }[];
};

export type Settings = {
  width: number;
  height: number;
  fps: number;
  mbps: number;
  auto: boolean;
  mirror: boolean;
  upside_down: boolean;
};

export type QrCode = { size: number; path: string };

export type View = {
  version: string;
  camera: CameraState;
  phase: 'searching' | 'linked' | 'lost' | 'stopped';
  link: {
    phone: string;
    route: 'cable' | 'tether' | 'wifi';
    /** 테더링 때문에 PC의 인터넷이 폰을 거쳐 나감. */
    internet: boolean;
    lenses: Lens[];
    state: Streaming | null;
    /** 예전 폰 앱은 알려 주지 않음. */
    battery: { level: number; charging: boolean } | null;
  } | null;
  usb: Issue | null;
  wifi: Issue | null;
  stream: Issue | null;
  on: boolean;
  since: number | null;
  phones: { id: string; name: string }[];
  settings: Settings;
  qr: QrCode | null;
  download: 'idle' | 'running' | 'failed';
};

export type Tick = { fps: number; mbps: number; latency: number | null };
export type Message = { t: 'view'; view: View } | ({ t: 'tick' } & Tick) | { t: 'closing' };

export const watch = (on: (m: Message) => void) => invoke<void>('watch', { channel: new Channel<Message>(on) });
export const openPreview = (on: (packet: ArrayBuffer) => void) =>
  invoke<void>('preview', { channel: new Channel<ArrayBuffer>(on) });
export const closePreview = () => invoke<void>('close_preview');
export const seen = (count: number) => invoke<void>('seen', { count });

export const switchOutput = (on: boolean) => invoke<void>('switch', { on });
export const retry = () => invoke<void>('retry');
export const setLens = (id: string) => invoke<void>('lens', { id });
export const changeSettings = (settings: Settings) => invoke<void>('change_settings', { settings });
export const pair = (on: boolean) => invoke<void>('pair', { on });
export const connectTo = (address: string) => invoke<void>('connect_to', { address });
export const pick = (serial: string) => invoke<void>('pick', { serial });
export const askAgain = () => invoke<void>('ask_again');
export const forget = (id: string) => invoke<void>('forget', { id });
export const install = () => invoke<void>('install');
export const uninstall = () => invoke<void>('uninstall');
export const download = () => invoke<void>('download');
export const readLog = () => invoke<string>('log');
export const appCode = () => invoke<QrCode>('app_code');
export const open = (what: 'camera_privacy' | 'sdk_terms' | 'project') => invoke<void>('open', { what });
export const closing = (quit: boolean) => invoke<void>('closing', { quit });

let waiting: Partial<Controls> | null = null;
let sending: Promise<void> | null = null;

/** 슬라이더를 끄는 동안에는 마지막 값만 차례대로 보냄. 다 보내면 끝남. */
export function adjust(change: Partial<Controls>): Promise<void> {
  waiting = { ...waiting, ...change };
  sending ??= (async () => {
    try {
      while (waiting) {
        const set = waiting;
        waiting = null;
        await invoke('adjust', { set });
      }
    } finally {
      sending = null;
    }
  })();
  return sending;
}
