import { invoke } from "@tauri-apps/api/core";

/** Mirror of `AppInfo` in `src-tauri/src/lib.rs` (serialised in camelCase). */
export interface AppInfo {
  name: string;
  version: string;
  tauriVersion: string;
  os: string;
  arch: string;
  /** Always `false`: BrickStreet sends no telemetry (docs/PRD.md §1). */
  telemetry: boolean;
}

export function getAppInfo(): Promise<AppInfo> {
  return invoke<AppInfo>("app_info");
}
