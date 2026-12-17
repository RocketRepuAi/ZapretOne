export type ConnectionPhase =
  | "disconnected"
  | "startingZapret"
  | "connectingCloudflare"
  | "probing"
  | "connected"
  | "disconnecting"
  | "error";

export type WarpStatus =
  | "connected"
  | "connecting"
  | "disconnected"
  | "registrationMissing"
  | "notInstalled"
  | { unknown: string };

export interface AppConfig {
  selectedStrategy: string | null;
  cloudflareMode: string;
  cloudflareProtocol: string;
  gameFilterEnabled: boolean;
  youtubeWsMode: string;
  autoStart: boolean;
  startMinimized: boolean;
  autoConnect: boolean;
  autoCheckUpdates: boolean;
  minimizeToTray: boolean;
  fastReconnectEnabled: boolean;
  warmStandbySecs: number;
  testUrl: string;
  installedZapretVersion: string | null;
  onboardingCompleted: boolean;
}

export interface EnvironmentStatus {
  zapretInstalled: boolean;
  cloudflareInstalled: boolean;
  zapretVersion: string | null;
  strategies: string[];
  warpStatus: WarpStatus;
  hasBackup: boolean;
  zapretPath: string;
}

export interface StatusSnapshot {
  phase: ConnectionPhase;
  activeStrategy: string | null;
  latencyMs: number | null;
  errorMessage: string | null;
  warpStatus: WarpStatus;
  standbyStrategy: string | null;
  standbyExpiresAtMs: number | null;
}

export interface LogEntry {
  timestamp: string;
  level: "info" | "success" | "warn" | "error" | string;
  message: string;
}

export interface ProbeResult {
  strategy: string;
  success: boolean;
  latencyMs: number | null;
  error: string | null;
}

export interface ProbeProgressPayload {
  currentIndex: number;
  total: number;
  currentStrategy: string;
  results: ProbeResult[];
}

export interface ZapretReleaseInfo {
  tagName: string;
  name: string;
  publishedAt: string | null;
  zipUrl: string | null;
  htmlUrl: string;
  installedVersion: string | null;
  updateAvailable: boolean;
  hasBackup: boolean;
}

export interface AppReleaseInfo {
  currentVersion: string;
  latestVersion: string;
  installerUrl: string | null;
  htmlUrl: string;
  updateAvailable: boolean;
}
