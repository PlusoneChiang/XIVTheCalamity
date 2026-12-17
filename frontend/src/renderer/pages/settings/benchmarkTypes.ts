import { handleApiResponse } from '../../utils/apiError.ts';

export interface BenchmarkResult {
  id: string;
  localTime: string;
  score: number;
  averageFps: number;
  width: number;
  height: number;
  preset: number;
  rank: number;
  fps: number[];
  loadingMs: number[];
  reportedSettings?: Record<string, number>;
  settings: Record<string, number>;
  environment: Record<string, string | number | boolean>;
  saveFailed?: boolean;
}

export async function loadHistory(): Promise<BenchmarkResult[]> {
  return handleApiResponse<BenchmarkResult[]>(await window.xivtc.backend.call('/api/game/benchmark/history'));
}
