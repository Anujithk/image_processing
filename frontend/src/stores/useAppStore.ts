import { create } from 'zustand';
import { api } from '../services/api';
import type {
  AnalysisJob,
  GlobalPaletteSummary,
  HealthStatus,
  ImageItem,
  SavedPreset,
  ShuffleConfiguration,
  ShuffleSessionResponse,
} from '../types/api';

export type WorkspaceTab =
  | 'dashboard'
  | 'upload'
  | 'analysis'
  | 'configure'
  | 'ai'
  | 'results';

export const DEFAULT_SHUFFLE_CONFIG: ShuffleConfiguration = {
  shuffle_mode: 'gradient',
  color_sequence: [],
  start_color: null,
  end_color: null,
  mood: null,
  brightness: { minimum: null, maximum: null, direction: null },
  saturation: null,
  saturation_min: null,
  saturation_max: null,
  transition: 'smooth',
  exclude_colors: [],
  include_colors: [],
  optimization: 'balanced',
  warm_first: true,
  num_arrangements: 2,
};

interface AppStore {
  activeTab: WorkspaceTab;
  setActiveTab: (tab: WorkspaceTab) => void;

  health: HealthStatus | null;
  images: ImageItem[];
  selectedIds: string[];
  palette: GlobalPaletteSummary | null;
  presets: SavedPreset[];
  sessions: ShuffleSessionResponse[];
  currentSession: ShuffleSessionResponse | null;
  activeVariantIndex: number;
  activeJob: AnalysisJob | null;

  config: ShuffleConfiguration;
  loading: boolean;
  error: string | null;
  uploadProgress: number | null;

  setConfig: (updater: (prev: ShuffleConfiguration) => ShuffleConfiguration) => void;
  setFullConfig: (cfg: ShuffleConfiguration) => void;
  setCurrentSession: (session: ShuffleSessionResponse, variantIdx?: number) => void;
  setActiveVariantIndex: (idx: number) => void;
  toggleSelect: (id: string) => void;
  selectAll: () => void;
  clearSelection: () => void;
  clearError: () => void;

  refreshAll: () => Promise<void>;
  uploadFiles: (files: File[]) => Promise<void>;
  deleteImage: (id: string) => Promise<void>;
  deleteSelected: () => Promise<void>;
  triggerReanalyze: (force?: boolean) => Promise<void>;
  pollJob: (jobId: string) => Promise<void>;
  executeShuffle: (useSelectedOnly?: boolean) => Promise<void>;
  regenerateCurrent: () => Promise<void>;
  saveManualOrder: (newOrder: string[]) => Promise<void>;
  saveCurrentPreset: (name: string) => Promise<void>;
  deletePreset: (id: string) => Promise<void>;
}

export const useAppStore = create<AppStore>((set, get) => ({
  activeTab: 'dashboard',
  setActiveTab: (activeTab) => set({ activeTab }),

  health: null,
  images: [],
  selectedIds: [],
  palette: null,
  presets: [],
  sessions: [],
  currentSession: null,
  activeVariantIndex: 0,
  activeJob: null,

  config: DEFAULT_SHUFFLE_CONFIG,
  loading: false,
  error: null,
  uploadProgress: null,

  setConfig: (updater) => set((s) => ({ config: updater(s.config) })),
  setFullConfig: (config) => set({ config }),
  setCurrentSession: (session, variantIdx = 0) =>
    set({ currentSession: session, activeVariantIndex: variantIdx }),
  setActiveVariantIndex: (activeVariantIndex) => set({ activeVariantIndex }),

  toggleSelect: (id) =>
    set((s) => ({
      selectedIds: s.selectedIds.includes(id)
        ? s.selectedIds.filter((x) => x !== id)
        : [...s.selectedIds, id],
    })),

  selectAll: () => set((s) => ({ selectedIds: s.images.map((i) => i.id) })),
  clearSelection: () => set({ selectedIds: [] }),
  clearError: () => set({ error: null }),

  refreshAll: async () => {
    try {
      const [health, imgRes, palette, presetRes, sessRes] = await Promise.all([
        api.health(),
        api.listImages(),
        api.getPalette(),
        api.listPresets(),
        api.listShuffles(),
      ]);
      set((s) => ({
        health,
        images: imgRes.images,
        palette,
        presets: presetRes.presets,
        sessions: sessRes.sessions,
        currentSession: s.currentSession ?? sessRes.sessions[0] ?? null,
      }));
    } catch (e) {
      set({ error: e instanceof Error ? e.message : 'Failed to load workspace data' });
    }
  },

  uploadFiles: async (files) => {
    if (!files.length) return;
    set({ loading: true, uploadProgress: 0, error: null });
    try {
      // For batches <= 40 analyze immediately; larger batches queue async background job
      const autoAnalyze = files.length <= 40;
      const res = await api.uploadImages(
        files,
        (pct) => set({ uploadProgress: pct }),
        autoAnalyze,
      );
      await get().refreshAll();
      if (res.failures.length > 0) {
        set({
          error: `${res.failures.length} file(s) skipped: ${res.failures
            .map((f) => `${f.filename} (${f.reason})`)
            .join(', ')}`,
        });
      }
      if (res.analysis_job_id) {
        void get().pollJob(res.analysis_job_id);
      }
    } catch (e) {
      set({ error: e instanceof Error ? e.message : 'Upload failed' });
    } finally {
      set({ loading: false, uploadProgress: null });
    }
  },

  deleteImage: async (id) => {
    set({ loading: true, error: null });
    try {
      await api.deleteImage(id);
      set((s) => ({
        images: s.images.filter((i) => i.id !== id),
        selectedIds: s.selectedIds.filter((x) => x !== id),
      }));
      await get().refreshAll();
    } catch (e) {
      set({ error: e instanceof Error ? e.message : 'Delete failed' });
    } finally {
      set({ loading: false });
    }
  },

  deleteSelected: async () => {
    const ids = get().selectedIds;
    if (!ids.length) return;
    set({ loading: true, error: null });
    try {
      await api.batchDeleteImages(ids);
      set({ selectedIds: [] });
      await get().refreshAll();
    } catch (e) {
      set({ error: e instanceof Error ? e.message : 'Batch delete failed' });
    } finally {
      set({ loading: false });
    }
  },

  triggerReanalyze: async (force = false) => {
    set({ error: null });
    try {
      const job = await api.analyzeImages(undefined, force);
      set({ activeJob: job });
      await get().pollJob(job.id);
    } catch (e) {
      set({ error: e instanceof Error ? e.message : 'Analysis failed' });
    }
  },

  pollJob: async (jobId) => {
    const poll = async () => {
      try {
        const job = await api.getJob(jobId);
        set({ activeJob: job });
        if (job.status === 'queued' || job.status === 'running') {
          setTimeout(poll, 500);
        } else {
          await get().refreshAll();
        }
      } catch {
        // stop polling on network failure
      }
    };
    await poll();
  },

  executeShuffle: async (useSelectedOnly = false) => {
    const { config, selectedIds } = get();
    set({ loading: true, error: null });
    try {
      const res = await api.runShuffle({
        image_ids: useSelectedOnly && selectedIds.length > 0 ? selectedIds : undefined,
        configuration: config,
      });
      set((s) => ({
        currentSession: res,
        activeVariantIndex: 0,
        sessions: [res, ...s.sessions.filter((x) => x.session.id !== res.session.id)],
        activeTab: 'results',
      }));
    } catch (e) {
      set({ error: e instanceof Error ? e.message : 'Shuffle failed' });
    } finally {
      set({ loading: false });
    }
  },

  regenerateCurrent: async () => {
    const cur = get().currentSession;
    if (!cur) return;
    set({ loading: true, error: null });
    try {
      const updated = await api.regenerateShuffle(cur.session.id, 1);
      set({
        currentSession: updated,
        activeVariantIndex: updated.results.length - 1,
      });
    } catch (e) {
      set({ error: e instanceof Error ? e.message : 'Regenerate failed' });
    } finally {
      set({ loading: false });
    }
  },

  saveManualOrder: async (newOrder) => {
    const cur = get().currentSession;
    set({ loading: true, error: null });
    try {
      const updated = await api.saveManualShuffle({
        session_id: cur?.session.id,
        image_order: newOrder,
        configuration: cur?.session.configuration ?? get().config,
      });
      set({
        currentSession: updated,
        activeVariantIndex: updated.results.length - 1,
      });
    } catch (e) {
      set({ error: e instanceof Error ? e.message : 'Failed to save manual arrangement' });
    } finally {
      set({ loading: false });
    }
  },

  saveCurrentPreset: async (name) => {
    set({ error: null });
    try {
      const preset = await api.createPreset({
        name,
        configuration: get().config,
      });
      set((s) => ({ presets: [preset, ...s.presets] }));
    } catch (e) {
      set({ error: e instanceof Error ? e.message : 'Failed to save preset' });
    }
  },

  deletePreset: async (id) => {
    try {
      await api.deletePreset(id);
      set((s) => ({ presets: s.presets.filter((p) => p.id !== id) }));
    } catch (e) {
      set({ error: e instanceof Error ? e.message : 'Failed to delete preset' });
    }
  },
}));
