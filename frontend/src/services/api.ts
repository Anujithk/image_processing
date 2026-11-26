import type {
  AiInterpretResponse,
  AnalysisJob,
  Collection,
  GlobalPaletteSummary,
  HealthStatus,
  ImageItem,
  SavedPreset,
  ShuffleConfiguration,
  ShuffleSessionResponse,
  UploadResponse,
} from '../types/api';

const API_BASE = import.meta.env.VITE_API_BASE_URL ?? '';

async function requestJson<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(`${API_BASE}${path}`, {
    ...init,
    headers: {
      ...(init?.body instanceof FormData ? {} : { 'Content-Type': 'application/json' }),
      ...init?.headers,
    },
  });

  if (!res.ok) {
    let message = `HTTP ${res.status}`;
    try {
      const errBody = await res.json();
      message = errBody?.error?.message || message;
    } catch {
      // ignore non-json error
    }
    throw new Error(message);
  }
  return res.json() as Promise<T>;
}

export const api = {
  health: () => requestJson<HealthStatus>('/api/health'),

  listImages: (params?: { category?: string; temperature?: string; q?: string }) => {
    const qs = new URLSearchParams();
    if (params?.category) qs.set('category', params.category);
    if (params?.temperature) qs.set('temperature', params.temperature);
    if (params?.q) qs.set('q', params.q);
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return requestJson<{ total: number; images: ImageItem[] }>(`/api/images${suffix}`);
  },

  uploadImages: (
    files: File[],
    onProgress?: (pct: number) => void,
    autoAnalyze = true,
  ): Promise<UploadResponse> => {
    return new Promise((resolve, reject) => {
      const form = new FormData();
      files.forEach((f) => form.append('files', f));
      const xhr = new XMLHttpRequest();
      xhr.open('POST', `${API_BASE}/api/images/upload?auto_analyze=${autoAnalyze}`);
      xhr.upload.onprogress = (ev) => {
        if (ev.lengthComputable && onProgress) {
          onProgress(Math.round((ev.loaded / ev.total) * 100));
        }
      };
      xhr.onload = () => {
        if (xhr.status >= 200 && xhr.status < 300) {
          try {
            resolve(JSON.parse(xhr.responseText));
          } catch (e) {
            reject(e);
          }
        } else {
          try {
            const err = JSON.parse(xhr.responseText);
            reject(new Error(err?.error?.message || `Upload failed (${xhr.status})`));
          } catch {
            reject(new Error(`Upload failed (${xhr.status})`));
          }
        }
      };
      xhr.onerror = () => reject(new Error('Network error during upload'));
      xhr.send(form);
    });
  },

  deleteImage: (id: string) => requestJson<{ deleted: string }>(`/api/images/${id}`, { method: 'DELETE' }),

  batchDeleteImages: (image_ids: string[]) =>
    requestJson<{ deleted_count: number }>('/api/images/batch-delete', {
      method: 'POST',
      body: JSON.stringify({ image_ids }),
    }),

  analyzeImages: (image_ids?: string[], force = false) =>
    requestJson<AnalysisJob>('/api/images/analyze', {
      method: 'POST',
      body: JSON.stringify({ image_ids, force }),
    }),

  getJob: (id: string) => requestJson<AnalysisJob>(`/api/jobs/${id}`),
  cancelJob: (id: string) => requestJson<AnalysisJob>(`/api/jobs/${id}/cancel`, { method: 'POST' }),

  getPalette: () => requestJson<GlobalPaletteSummary>('/api/colors/palette'),

  runShuffle: (payload: {
    image_ids?: string[];
    configuration: ShuffleConfiguration;
    name?: string;
  }) =>
    requestJson<ShuffleSessionResponse>('/api/shuffle', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  listShuffles: () =>
    requestJson<{ sessions: ShuffleSessionResponse[] }>('/api/shuffle'),

  interpretAiPrompt: (prompt: string) =>
    requestJson<AiInterpretResponse>('/api/ai/interpret', {
      method: 'POST',
      body: JSON.stringify({ prompt }),
    }),

  runAiShuffle: (payload: {
    prompt: string;
    image_ids?: string[];
    override_configuration?: ShuffleConfiguration;
  }) =>
    requestJson<{ interpretation: AiInterpretResponse; shuffle: ShuffleSessionResponse }>(
      '/api/shuffle/ai',
      {
        method: 'POST',
        body: JSON.stringify(payload),
      },
    ),

  regenerateShuffle: (session_id: string, count = 2) =>
    requestJson<ShuffleSessionResponse>('/api/shuffle/regenerate', {
      method: 'POST',
      body: JSON.stringify({ session_id, count }),
    }),

  saveManualShuffle: (payload: {
    session_id?: string;
    image_order: string[];
    configuration?: ShuffleConfiguration;
  }) =>
    requestJson<ShuffleSessionResponse>('/api/shuffle/manual', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  exportUrl: (sessionId: string, format: 'json' | 'csv') =>
    `${API_BASE}/api/shuffle/${sessionId}/export?format=${format}`,

  listPresets: () => requestJson<{ presets: SavedPreset[] }>('/api/presets'),
  createPreset: (payload: { name: string; description?: string; configuration: ShuffleConfiguration }) =>
    requestJson<SavedPreset>('/api/presets', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  deletePreset: (id: string) =>
    requestJson<{ deleted: string }>(`/api/presets/${id}`, { method: 'DELETE' }),

  listCollections: () => requestJson<{ collections: Collection[] }>('/api/collections'),

  mediaUrl: (path: string) => `${API_BASE}${path}`,
};
