import { useEffect, useMemo, useState } from 'react';
import {
  Download,
  GripVertical,
  Grid,
  LayoutGrid,
  Maximize2,
  RefreshCw,
  Save,
  SlidersHorizontal,
  X,
} from 'lucide-react';
import { api } from '../services/api';
import { useAppStore } from '../stores/useAppStore';
import type { ImageItem } from '../types/api';
import { cn } from '../utils/color';
import { Badge, Button, Card, SectionTitle } from '../components/ui/primitives';

type ViewMode = 'grid' | 'masonry' | 'sequential' | 'original';

export function ResultWorkspacePage() {
  const {
    images,
    currentSession,
    activeVariantIndex,
    setActiveVariantIndex,
    regenerateCurrent,
    saveManualOrder,
    setActiveTab,
    loading,
  } = useAppStore();

  const [viewMode, setViewMode] = useState<ViewMode>('grid');
  const [manualOrder, setManualOrder] = useState<string[]>([]);
  const [dragIdx, setDragIdx] = useState<number | null>(null);
  const [dirtyOrder, setDirtyOrder] = useState(false);
  const [fullscreenIdx, setFullscreenIdx] = useState<number | null>(null);

  const activeResult = currentSession?.results[activeVariantIndex] ?? currentSession?.results[0];

  useEffect(() => {
    if (activeResult) {
      setManualOrder(activeResult.image_order);
      setDirtyOrder(false);
    }
  }, [activeResult]);

  const imageById = useMemo(() => {
    const map = new Map<string, ImageItem>();
    images.forEach((img) => map.set(img.id, img));
    return map;
  }, [images]);

  if (!currentSession || !activeResult) {
    return (
      <div className="space-y-6">
        <SectionTitle
          title="Result Studio"
          subtitle="Visualize colour ribbons, optimization scores, and refine arrangements"
        />
        <Card className="p-12 text-center space-y-4">
          <p className="text-sm text-zinc-400">
            No shuffle result generated yet. Configure a shuffle or use an AI prompt to arrange your library.
          </p>
          <div className="flex justify-center gap-3">
            <Button variant="secondary" onClick={() => setActiveTab('configure')}>
              Open Shuffle Engine
            </Button>
            <Button onClick={() => setActiveTab('ai')}>Use AI Prompt</Button>
          </div>
        </Card>
      </div>
    );
  }

  const displayedIds = viewMode === 'original' ? images.map((i) => i.id) : manualOrder;
  const displayedImages = displayedIds
    .map((id) => imageById.get(id))
    .filter((x): x is ImageItem => Boolean(x));

  const meta = activeResult.result_metadata;

  const handleDropOn = (targetIdx: number) => {
    if (dragIdx === null || dragIdx === targetIdx || viewMode === 'original') return;
    const next = [...manualOrder];
    const [moved] = next.splice(dragIdx, 1);
    next.splice(targetIdx, 0, moved);
    setManualOrder(next);
    setDragIdx(null);
    setDirtyOrder(true);
  };

  return (
    <div className="space-y-6">
      <SectionTitle
        title="Result Studio"
        subtitle={`Session ${currentSession.session.shuffle_mode} • Strategy: ${meta.strategy_used}`}
        action={
          <div className="flex flex-wrap items-center gap-2">
            {dirtyOrder && (
              <Button
                size="sm"
                onClick={() => saveManualOrder(manualOrder)}
                disabled={loading}
              >
                <Save className="w-3.5 h-3.5" /> Save Manual Order
              </Button>
            )}
            <Button
              variant="secondary"
              size="sm"
              onClick={regenerateCurrent}
              disabled={loading}
            >
              <RefreshCw className="w-3.5 h-3.5" /> Regenerate
            </Button>
            <a
              href={api.exportUrl(currentSession.session.id, 'json')}
              target="_blank"
              rel="noreferrer"
            >
              <Button variant="secondary" size="sm">
                <Download className="w-3.5 h-3.5" /> JSON
              </Button>
            </a>
            <a
              href={api.exportUrl(currentSession.session.id, 'csv')}
              target="_blank"
              rel="noreferrer"
            >
              <Button variant="secondary" size="sm">
                <Download className="w-3.5 h-3.5" /> CSV
              </Button>
            </a>
          </div>
        }
      />

      {/* Metrics & Variants */}
      <div className="grid grid-cols-2 lg:grid-cols-5 gap-3">
        <Card className="p-4">
          <div className="text-[11px] text-zinc-400">Shuffle Score</div>
          <div className="mt-1 text-2xl font-semibold text-emerald-400 font-mono">
            {meta.optimization_score.toFixed(1)}
          </div>
        </Card>
        <Card className="p-4">
          <div className="text-[11px] text-zinc-400">Smoothness</div>
          <div className="mt-1 text-2xl font-semibold font-mono">
            {meta.smoothness_score.toFixed(1)}%
          </div>
        </Card>
        <Card className="p-4">
          <div className="text-[11px] text-zinc-400">Mean ΔE2000</div>
          <div className="mt-1 text-2xl font-semibold font-mono">
            {meta.average_delta_e.toFixed(2)}
          </div>
        </Card>
        <Card className="p-4">
          <div className="text-[11px] text-zinc-400">Arranged / Filtered</div>
          <div className="mt-1 text-2xl font-semibold font-mono">
            {displayedImages.length}
            <span className="text-xs text-zinc-500 ml-1">(-{meta.filtered_out_count})</span>
          </div>
        </Card>
        <Card className="p-4">
          <div className="text-[11px] text-zinc-400">Compute Time</div>
          <div className="mt-1 text-2xl font-semibold font-mono">{meta.duration_ms} ms</div>
        </Card>
      </div>

      {/* Color Transition Ribbon */}
      <Card className="p-4 space-y-2.5">
        <div className="flex items-center justify-between text-xs">
          <span className="font-medium text-zinc-300">Colour Transition Ribbon</span>
          <span className="text-zinc-500">Drag photos below to manually refine sequence</span>
        </div>
        <div className="flex h-6 rounded-lg overflow-hidden border border-zinc-800">
          {meta.color_ribbon.map((hex, i) => (
            <div
              key={i}
              title={`#${i + 1}: ${hex}`}
              className="flex-1 transition-all"
              style={{ backgroundColor: hex }}
            />
          ))}
        </div>
      </Card>

      {/* Variant & View Switcher */}
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div className="flex flex-wrap items-center gap-1.5">
          {currentSession.results.map((r, idx) => (
            <button
              key={r.id}
              onClick={() => setActiveVariantIndex(idx)}
              className={cn(
                'px-3 py-1.5 rounded-lg text-xs border transition-colors',
                idx === activeVariantIndex
                  ? 'bg-zinc-100 text-zinc-950 border-zinc-100 font-medium'
                  : 'border-zinc-800 text-zinc-400 hover:text-zinc-200',
              )}
            >
              Variant #{idx + 1} ({r.result_metadata.optimization_score.toFixed(1)})
            </button>
          ))}
        </div>

        <div className="flex items-center gap-1 bg-zinc-900 p-1 rounded-lg border border-zinc-800 text-xs">
          {(
            [
              { id: 'grid', label: 'Grid', icon: Grid },
              { id: 'masonry', label: 'Masonry', icon: LayoutGrid },
              { id: 'sequential', label: 'Sequence', icon: SlidersHorizontal },
              { id: 'original', label: 'Original', icon: RefreshCw },
            ] as const
          ).map((v) => {
            const Icon = v.icon;
            return (
              <button
                key={v.id}
                onClick={() => setViewMode(v.id)}
                className={cn(
                  'px-2.5 py-1.5 rounded-md flex items-center gap-1.5 transition-colors',
                  viewMode === v.id
                    ? 'bg-zinc-800 text-zinc-100 font-medium'
                    : 'text-zinc-400 hover:text-zinc-200',
                )}
              >
                <Icon className="w-3.5 h-3.5" />
                {v.label}
              </button>
            );
          })}
        </div>
      </div>

      {/* Views */}
      {viewMode === 'sequential' ? (
        <div className="flex gap-4 overflow-x-auto pb-4">
          {displayedImages.map((img, idx) => (
            <Card
              key={img.id}
              draggable
              onDragStart={() => setDragIdx(idx)}
              onDragOver={(e) => e.preventDefault()}
              onDrop={() => handleDropOn(idx)}
              className="w-64 shrink-0 overflow-hidden cursor-grab active:cursor-grabbing"
            >
              <div className="aspect-[4/3] bg-zinc-950 relative">
                <img
                  src={api.mediaUrl(img.thumbnail_url)}
                  alt={img.original_filename}
                  className="h-full w-full object-cover"
                />
                <Badge className="absolute top-2 left-2">#{idx + 1}</Badge>
                <button
                  onClick={() => setFullscreenIdx(idx)}
                  className="absolute top-2 right-2 p-1.5 rounded bg-zinc-950/70 text-zinc-200"
                >
                  <Maximize2 className="w-3.5 h-3.5" />
                </button>
              </div>
              <div className="p-3 space-y-1.5 text-xs">
                <div className="truncate font-medium">{img.original_filename}</div>
                {meta.transitions[idx] && (
                  <div className="text-[11px] text-zinc-500">
                    Next ΔE₀₀: {meta.transitions[idx].delta_e2000}
                  </div>
                )}
              </div>
            </Card>
          ))}
        </div>
      ) : viewMode === 'masonry' ? (
        <div className="columns-2 md:columns-3 lg:columns-4 gap-4 space-y-4">
          {displayedImages.map((img, idx) => (
            <Card
              key={img.id}
              draggable
              onDragStart={() => setDragIdx(idx)}
              onDragOver={(e) => e.preventDefault()}
              onDrop={() => handleDropOn(idx)}
              className="break-inside-avoid overflow-hidden group cursor-grab"
            >
              <div className="relative">
                <img
                  src={api.mediaUrl(img.thumbnail_url)}
                  alt={img.original_filename}
                  className="w-full h-auto object-cover"
                />
                <Badge className="absolute top-2 left-2">#{idx + 1}</Badge>
                <button
                  onClick={() => setFullscreenIdx(idx)}
                  className="absolute top-2 right-2 p-1.5 rounded bg-zinc-950/75 text-zinc-200 opacity-0 group-hover:opacity-100"
                >
                  <Maximize2 className="w-3.5 h-3.5" />
                </button>
              </div>
            </Card>
          ))}
        </div>
      ) : (
        <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 gap-4">
          {displayedImages.map((img, idx) => (
            <Card
              key={img.id}
              draggable={viewMode !== 'original'}
              onDragStart={() => setDragIdx(idx)}
              onDragOver={(e) => e.preventDefault()}
              onDrop={() => handleDropOn(idx)}
              className={cn(
                'overflow-hidden group relative',
                viewMode !== 'original' && 'cursor-grab active:cursor-grabbing',
              )}
            >
              <div className="aspect-square bg-zinc-950 relative overflow-hidden">
                <img
                  src={api.mediaUrl(img.thumbnail_url)}
                  alt={img.original_filename}
                  className="h-full w-full object-cover"
                />
                <Badge className="absolute top-2 left-2">#{idx + 1}</Badge>
                {viewMode !== 'original' && (
                  <span className="absolute bottom-2 left-2 p-1 rounded bg-zinc-950/70 text-zinc-300 opacity-0 group-hover:opacity-100">
                    <GripVertical className="w-3.5 h-3.5" />
                  </span>
                )}
                <button
                  onClick={() => setFullscreenIdx(idx)}
                  className="absolute top-2 right-2 p-1.5 rounded bg-zinc-950/75 text-zinc-200 opacity-0 group-hover:opacity-100"
                >
                  <Maximize2 className="w-3.5 h-3.5" />
                </button>
              </div>
              <div className="p-2.5 flex items-center justify-between gap-2 text-xs">
                <span className="truncate text-zinc-300">{img.original_filename}</span>
                {img.color_profile && (
                  <span
                    className="h-3 w-3 rounded-full shrink-0 border border-white/20"
                    style={{ backgroundColor: img.color_profile.average_color }}
                  />
                )}
              </div>
            </Card>
          ))}
        </div>
      )}

      {/* Fullscreen Lightbox */}
      {fullscreenIdx !== null && displayedImages[fullscreenIdx] && (
        <div
          className="fixed inset-0 z-50 bg-black/90 flex flex-col items-center justify-center p-6"
          onClick={() => setFullscreenIdx(null)}
        >
          <button
            className="absolute top-5 right-5 p-2 rounded-lg bg-zinc-900 text-zinc-200"
            onClick={() => setFullscreenIdx(null)}
          >
            <X className="w-5 h-5" />
          </button>
          <img
            src={api.mediaUrl(displayedImages[fullscreenIdx].file_url)}
            alt={displayedImages[fullscreenIdx].original_filename}
            className="max-h-[82vh] max-w-[90vw] object-contain rounded-lg"
            onClick={(e) => e.stopPropagation()}
          />
          <div
            className="mt-4 flex items-center gap-4 text-sm text-zinc-300"
            onClick={(e) => e.stopPropagation()}
          >
            <Button
              size="sm"
              variant="secondary"
              disabled={fullscreenIdx <= 0}
              onClick={() => setFullscreenIdx((i) => (i !== null ? i - 1 : null))}
            >
              Prev
            </Button>
            <span>
              #{fullscreenIdx + 1} / {displayedImages.length} —{' '}
              {displayedImages[fullscreenIdx].original_filename}
            </span>
            <Button
              size="sm"
              variant="secondary"
              disabled={fullscreenIdx >= displayedImages.length - 1}
              onClick={() => setFullscreenIdx((i) => (i !== null ? i + 1 : null))}
            >
              Next
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}
