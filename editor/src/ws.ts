export const BACKOFF_MS = [500, 1000, 2000, 4000];

export function backoffDelay(attempt: number): number {
  return BACKOFF_MS[Math.min(Math.max(attempt, 0), BACKOFF_MS.length - 1)];
}

export interface ConnectOptions {
  url: string;
  onMessage: (message: unknown) => void;
  onLive: (live: boolean) => void;
  onAuthFailed?: () => void;
  checkAuth?: () => Promise<boolean>;
  WebSocketCtor?: typeof WebSocket;
  schedule?: (fn: () => void, ms: number) => unknown;
}

export interface Connection {
  close: () => void;
}

export function socketUrl(): string {
  const scheme = location.protocol === "https:" ? "wss:" : "ws:";
  return `${scheme}//${location.host}/ws`;
}

export function connect(options: ConnectOptions): Connection {
  const Ctor = options.WebSocketCtor ?? WebSocket;
  const schedule = options.schedule ?? ((fn: () => void, ms: number) => setTimeout(fn, ms));
  let attempt = 0;
  let closed = false;
  let current: WebSocket | null = null;
  let opened = false;

  const open = () => {
    if (closed) return;
    const socket = new Ctor(options.url);
    current = socket;
    opened = false;
    socket.onopen = () => {
      opened = true;
      attempt = 0;
      options.onLive(true);
    };
    socket.onmessage = (event: MessageEvent) => {
      let parsed: unknown;
      try {
        parsed = JSON.parse(String(event.data));
      } catch {
        return;
      }
      options.onMessage(parsed);
    };
    socket.onclose = () => {
      if (closed || current !== socket) return;
      options.onLive(false);
      const retry = () => {
        if (closed) return;
        const delay = backoffDelay(attempt);
        attempt += 1;
        schedule(open, delay);
      };
      if (opened || !options.checkAuth) {
        retry();
        return;
      }
      options.checkAuth().then(
        (denied) => {
          if (closed) return;
          if (denied) {
            closed = true;
            options.onAuthFailed?.();
          } else {
            retry();
          }
        },
        retry,
      );
    };
  };

  open();

  return {
    close() {
      closed = true;
      current?.close();
    },
  };
}
