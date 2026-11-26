import { useState } from 'react';
import { BookmarkPlus, Play, RotateCcw } from 'lucide-react';
import { DEFAULT_SHUFFLE_CONFIG, useAppStore } from '../stores/useAppStore';
import type {
  BrightnessDirection,
  MoodPreset,
  OptimizationLevel,
  SaturationLevel,
  ShuffleMode,
  TransitionStyle,
} from '../types/api';
import { COLOR_NAMED_SWATCHES, cn } from '../utils/color';
import { Button, Card, SectionTitle } from '../components/ui/primitives';

const SHUFFLE_MODES: { id: ShuffleMode; title: string; desc: string }[] = [
  { id: 'gradient', title: 'Gradient Flow', desc: 'Smooth CIEDE2000 chromatic progression' },
  { id: 'similar', title: 'Similar Clusters', desc: 'Group visually similar colour families' },
  { id: 'complementary', title: 'Complementary', desc: 'Alternate opposing ~180° hues' },
  { id: 'monochromatic', title: 'Monochromatic', desc: 'Shades & intensities of one hue family' },
  { id: 'warm_cool', title: 'Warm / Cool', desc: 'Separate or transition warm & cool tones' },
  { id: 'brightness', title: 'Brightness / Sat', desc: 'Monotonic luminance or saturation curve' },
  { id: 'mood', title: 'Mood Aesthetic', desc: 'Visual mood scoring & smooth ordering' },
  { id: 'randomized_intelligent', title: 'Intelligent Random', desc: 'Varied stochastic constrained tours' },
];

const MOODS: { id: MoodPreset; label: string }[] = [
  { id: 'calm', label: 'Calm' },
  { id: 'cinematic', label: 'Cinematic' },
  { id: 'minimalist', label: 'Minimalist' },
  { id: 'vintage', label: 'Vintage' },
  { id: 'vibrant', label: 'Vibrant' },
  { id: 'pastel', label: 'Pastel' },
  { id: 'dark_aesthetic', label: 'Dark Aesthetic' },
  { id: 'natural', label: 'Natural' },
  { id: 'luxury', label: 'Luxury' },
  { id: 'warm_aesthetic', label: 'Warm Aesthetic' },
  { id: 'cool_aesthetic', label: 'Cool Aesthetic' },
];

export function ShuffleConfigPage() {
  const {
    config,
    setConfig,
    setFullConfig,
    executeShuffle,
    saveCurrentPreset,
    loading,
    images,
    selectedIds,
  } = useAppStore();

  const [presetName, setPresetName] = useState('');
  const [useSelectedOnly, setUseSelectedOnly] = useState(false);

  const toggleExcluded = (colorId: string) => {
    setConfig((prev) => ({
      ...prev,
      exclude_colors: prev.exclude_colors.includes(colorId)
        ? prev.exclude_colors.filter((c) => c !== colorId)
        : [...prev.exclude_colors, colorId],
    }));
  };

  return (
    <div className="space-y-6">
      <SectionTitle
        title="Shuffle Engine Configuration"
        subtitle="Configure mathematical optimization, perceptual colour constraints, and transition behavior"
        action={
          <div className="flex items-center gap-2.5">
            <Button
              variant="ghost"
              size="sm"
              onClick={() => setFullConfig(DEFAULT_SHUFFLE_CONFIG)}
            >
              <RotateCcw className="w-3.5 h-3.5" /> Reset
            </Button>
            <Button
              onClick={() => executeShuffle(useSelectedOnly)}
              disabled={loading || images.length === 0}
            >
              <Play className="w-4 h-4" />
              {loading ? 'Optimizing...' : 'Run Intelligent Shuffle'}
            </Button>
          </div>
        }
      />

      {selectedIds.length > 0 && (
        <Card className="p-3.5 flex items-center justify-between text-xs bg-indigo-950/30 border-indigo-500/30">
          <span>{selectedIds.length} photos currently selected in Upload Studio</span>
          <label className="flex items-center gap-2 cursor-pointer">
            <input
              type="checkbox"
              checked={useSelectedOnly}
              onChange={(e) => setUseSelectedOnly(e.target.checked)}
              className="rounded border-zinc-700"
            />
            <span>Shuffle selected photos only</span>
          </label>
        </Card>
      )}

      {/* Mode Selection */}
      <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-3">
        {SHUFFLE_MODES.map((m) => {
          const active = config.shuffle_mode === m.id;
          return (
            <button
              key={m.id}
              onClick={() => setConfig((p) => ({ ...p, shuffle_mode: m.id }))}
              className={cn(
                'p-4 rounded-xl border text-left transition-all',
                active
                  ? 'border-zinc-200 bg-zinc-800/80 shadow-sm'
                  : 'border-zinc-800 bg-zinc-900/40 hover:border-zinc-700',
              )}
            >
              <div className="text-sm font-medium text-zinc-100">{m.title}</div>
              <div className="mt-1 text-xs text-zinc-400">{m.desc}</div>
            </button>
          );
        })}
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
        {/* Start / End & Mood */}
        <Card className="p-5 space-y-5">
          <h3 className="text-sm font-semibold text-zinc-200">Colour Anchors & Mood</h3>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
            <div className="space-y-1.5">
              <label className="text-xs text-zinc-400">Starting Colour Anchor</label>
              <select
                value={config.start_color ?? ''}
                onChange={(e) =>
                  setConfig((p) => ({ ...p, start_color: e.target.value || null }))
                }
                className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-sm text-zinc-200"
              >
                <option value="">Automatic (Optimal)</option>
                {COLOR_NAMED_SWATCHES.map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.label}
                  </option>
                ))}
              </select>
            </div>

            <div className="space-y-1.5">
              <label className="text-xs text-zinc-400">Ending Colour Anchor</label>
              <select
                value={config.end_color ?? ''}
                onChange={(e) =>
                  setConfig((p) => ({ ...p, end_color: e.target.value || null }))
                }
                className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-sm text-zinc-200"
              >
                <option value="">Automatic (Open Tour)</option>
                {COLOR_NAMED_SWATCHES.map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.label}
                  </option>
                ))}
              </select>
            </div>
          </div>

          <div className="space-y-2">
            <label className="text-xs text-zinc-400">Mood Preset</label>
            <div className="flex flex-wrap gap-1.5">
              <button
                onClick={() => setConfig((p) => ({ ...p, mood: null }))}
                className={cn(
                  'px-2.5 py-1 rounded-md text-xs border',
                  config.mood === null
                    ? 'bg-zinc-100 text-zinc-950 border-zinc-100 font-medium'
                    : 'border-zinc-800 text-zinc-400',
                )}
              >
                None
              </button>
              {MOODS.map((m) => (
                <button
                  key={m.id}
                  onClick={() => setConfig((p) => ({ ...p, mood: m.id }))}
                  className={cn(
                    'px-2.5 py-1 rounded-md text-xs border transition-colors',
                    config.mood === m.id
                      ? 'bg-zinc-100 text-zinc-950 border-zinc-100 font-medium'
                      : 'border-zinc-800 text-zinc-300 hover:border-zinc-700',
                  )}
                >
                  {m.label}
                </button>
              ))}
            </div>
          </div>

          <div className="space-y-2">
            <label className="text-xs text-zinc-400">Exclude Colour Families</label>
            <div className="flex flex-wrap gap-2">
              {COLOR_NAMED_SWATCHES.map((s) => {
                const excluded = config.exclude_colors.includes(s.id);
                return (
                  <button
                    key={s.id}
                    onClick={() => toggleExcluded(s.id)}
                    className={cn(
                      'flex items-center gap-1.5 px-2.5 py-1 rounded-md text-xs border transition-all',
                      excluded
                        ? 'border-red-500/60 bg-red-500/15 text-red-200 line-through'
                        : 'border-zinc-800 bg-zinc-950 text-zinc-300 hover:border-zinc-700',
                    )}
                  >
                    <span
                      className="h-2.5 w-2.5 rounded-full border border-white/20"
                      style={{ backgroundColor: s.hex }}
                    />
                    {s.label}
                  </button>
                );
              })}
            </div>
          </div>
        </Card>

        {/* Brightness, Saturation & Solver Controls */}
        <Card className="p-5 space-y-5">
          <h3 className="text-sm font-semibold text-zinc-200">
            Tone Filters & Optimization Solver
          </h3>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
            <div className="space-y-1.5">
              <div className="flex justify-between text-xs text-zinc-400">
                <span>Min Brightness</span>
                <span>{Math.round((config.brightness.minimum ?? 0) * 100)}%</span>
              </div>
              <input
                type="range"
                min={0}
                max={1}
                step={0.05}
                value={config.brightness.minimum ?? 0}
                onChange={(e) => {
                  const val = parseFloat(e.target.value);
                  setConfig((p) => ({
                    ...p,
                    brightness: { ...p.brightness, minimum: val === 0 ? null : val },
                  }));
                }}
                className="w-full accent-zinc-200"
              />
            </div>

            <div className="space-y-1.5">
              <div className="flex justify-between text-xs text-zinc-400">
                <span>Max Brightness</span>
                <span>{Math.round((config.brightness.maximum ?? 1) * 100)}%</span>
              </div>
              <input
                type="range"
                min={0}
                max={1}
                step={0.05}
                value={config.brightness.maximum ?? 1}
                onChange={(e) => {
                  const val = parseFloat(e.target.value);
                  setConfig((p) => ({
                    ...p,
                    brightness: { ...p.brightness, maximum: val === 1 ? null : val },
                  }));
                }}
                className="w-full accent-zinc-200"
              />
            </div>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
            <div className="space-y-1.5">
              <label className="text-xs text-zinc-400">Brightness / Sat Direction</label>
              <select
                value={config.brightness.direction ?? ''}
                onChange={(e) =>
                  setConfig((p) => ({
                    ...p,
                    brightness: {
                      ...p.brightness,
                      direction: (e.target.value || null) as BrightnessDirection | null,
                    },
                  }))
                }
                className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-sm text-zinc-200"
              >
                <option value="">Default</option>
                <option value="dark_to_light">Dark to Light</option>
                <option value="light_to_dark">Light to Dark</option>
                <option value="low_to_high_saturation">Low to High Saturation</option>
                <option value="high_to_low_saturation">High to Low Saturation</option>
              </select>
            </div>

            <div className="space-y-1.5">
              <label className="text-xs text-zinc-400">Saturation Tier</label>
              <select
                value={config.saturation ?? 'any'}
                onChange={(e) =>
                  setConfig((p) => ({
                    ...p,
                    saturation: e.target.value === 'any' ? null : (e.target.value as SaturationLevel),
                  }))
                }
                className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-sm text-zinc-200"
              >
                <option value="any">Any Saturation</option>
                <option value="low">Low / Muted</option>
                <option value="medium">Medium / Balanced</option>
                <option value="high">High / Vibrant</option>
              </select>
            </div>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-3 gap-4">
            <div className="space-y-1.5">
              <label className="text-xs text-zinc-400">Transition Style</label>
              <select
                value={config.transition ?? 'smooth'}
                onChange={(e) =>
                  setConfig((p) => ({ ...p, transition: e.target.value as TransitionStyle }))
                }
                className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-sm text-zinc-200"
              >
                <option value="smooth">Smooth</option>
                <option value="dynamic">Dynamic</option>
                <option value="clustered">Clustered</option>
              </select>
            </div>

            <div className="space-y-1.5">
              <label className="text-xs text-zinc-400">Optimization Depth</label>
              <select
                value={config.optimization ?? 'balanced'}
                onChange={(e) =>
                  setConfig((p) => ({ ...p, optimization: e.target.value as OptimizationLevel }))
                }
                className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-sm text-zinc-200"
              >
                <option value="fast">Fast</option>
                <option value="balanced">Balanced</option>
                <option value="thorough">Thorough (SA + 2-opt)</option>
              </select>
            </div>

            <div className="space-y-1.5">
              <label className="text-xs text-zinc-400">Generated Variants</label>
              <input
                type="number"
                min={1}
                max={6}
                value={config.num_arrangements ?? 2}
                onChange={(e) =>
                  setConfig((p) => ({
                    ...p,
                    num_arrangements: Math.max(1, Math.min(6, Number(e.target.value) || 1)),
                  }))
                }
                className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-sm text-zinc-200"
              />
            </div>
          </div>

          <div className="pt-2 border-t border-zinc-800 flex items-center gap-2">
            <input
              type="text"
              placeholder="Preset name (e.g. Moody Teal Flow)"
              value={presetName}
              onChange={(e) => setPresetName(e.target.value)}
              className="flex-1 rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-200"
            />
            <Button
              size="sm"
              variant="secondary"
              disabled={!presetName.trim()}
              onClick={async () => {
                await saveCurrentPreset(presetName);
                setPresetName('');
              }}
            >
              <BookmarkPlus className="w-3.5 h-3.5" /> Save Preset
            </Button>
          </div>
        </Card>
      </div>
    </div>
  );
}
