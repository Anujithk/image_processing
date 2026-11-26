import { useState } from 'react';
import { useDropzone } from 'react-dropzone';
import { CheckSquare, Info, RefreshCw, Square, Trash2, UploadCloud } from 'lucide-react';
import { api } from '../services/api';
import { useAppStore } from '../stores/useAppStore';
import type { ImageItem } from '../types/api';
import { cn, formatBytes } from '../utils/color';
import { Badge, Button, Card, SectionTitle } from '../components/ui/primitives';

export function UploadWorkspacePage() {
  const {
    images,
    selectedIds,
    uploadProgress,
    loading,
    uploadFiles,
    toggleSelect,
    selectAll,
    clearSelection,
    deleteImage,
    deleteSelected,
    triggerReanalyze,
  } = useAppStore();

  const [inspected, setInspected] = useState<ImageItem | null>(null);

  const { getRootProps, getInputProps, isDragActive } = useDropzone({
    accept: {
      'image/jpeg': ['.jpg', '.jpeg'],
      'image/png': ['.png'],
      'image/webp': ['.webp'],
      'image/gif': ['.gif'],
      'image/bmp': ['.bmp'],
      'image/tiff': ['.tif', '.tiff'],
    },
    onDrop: (accepted) => {
      if (accepted.length > 0) {
        void uploadFiles(accepted);
      }
    },
  });

  return (
    <div className="space-y-6">
      <SectionTitle
        title="Upload Studio"
        subtitle="Drag & drop photos for SHA-256 deduplication, thumbnail generation, and CIELAB colour profiling"
        action={
          <div className="flex flex-wrap items-center gap-2">
            <Button
              variant="secondary"
              size="sm"
              onClick={() => triggerReanalyze(false)}
              disabled={loading || images.length === 0}
            >
              <RefreshCw className="w-3.5 h-3.5" />
              Analyze Unprocessed
            </Button>
            {selectedIds.length > 0 ? (
              <>
                <Button variant="ghost" size="sm" onClick={clearSelection}>
                  Clear ({selectedIds.length})
                </Button>
                <Button variant="danger" size="sm" onClick={deleteSelected} disabled={loading}>
                  <Trash2 className="w-3.5 h-3.5" />
                  Delete Selected
                </Button>
              </>
            ) : (
              images.length > 0 && (
                <Button variant="secondary" size="sm" onClick={selectAll}>
                  <CheckSquare className="w-3.5 h-3.5" />
                  Select All ({images.length})
                </Button>
              )
            )}
          </div>
        }
      />

      {/* Dropzone */}
      <div
        {...getRootProps()}
        className={cn(
          'rounded-2xl border-2 border-dashed p-10 text-center cursor-pointer transition-all',
          isDragActive
            ? 'border-indigo-400 bg-indigo-500/10'
            : 'border-zinc-800 bg-zinc-900/40 hover:border-zinc-700 hover:bg-zinc-900/70',
        )}
      >
        <input {...getInputProps()} />
        <UploadCloud className="w-10 h-10 mx-auto text-zinc-400 mb-3" />
        <p className="text-sm font-medium text-zinc-200">
          {isDragActive
            ? 'Drop photographs to ingest...'
            : 'Drag & drop photographs here, or click to browse'}
        </p>
        <p className="mt-1 text-xs text-zinc-500">
          Supports JPEG, PNG, WEBP, GIF, BMP, TIFF • Automatic duplicate hash detection
        </p>

        {uploadProgress !== null && (
          <div className="mt-5 max-w-md mx-auto space-y-1.5">
            <div className="flex justify-between text-xs text-zinc-400">
              <span>Uploading & generating thumbnails...</span>
              <span>{uploadProgress}%</span>
            </div>
            <div className="h-2 rounded-full bg-zinc-800 overflow-hidden">
              <div
                className="h-full bg-indigo-500 transition-all"
                style={{ width: `${uploadProgress}%` }}
              />
            </div>
          </div>
        )}
      </div>

      {/* Gallery */}
      <div className="flex items-center justify-between text-xs text-zinc-400">
        <span>Total Library Count: {images.length} images</span>
        <span>{selectedIds.length} selected</span>
      </div>

      <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 gap-4">
        {images.map((img) => {
          const selected = selectedIds.includes(img.id);
          return (
            <Card
              key={img.id}
              className={cn(
                'overflow-hidden group relative transition-all',
                selected && 'ring-2 ring-indigo-500 border-indigo-500/50',
              )}
            >
              <div className="aspect-[4/3] bg-zinc-950 relative overflow-hidden">
                <img
                  src={api.mediaUrl(img.thumbnail_url)}
                  alt={img.original_filename}
                  className="h-full w-full object-cover"
                  loading="lazy"
                />
                <button
                  onClick={() => toggleSelect(img.id)}
                  className="absolute top-2 left-2 p-1 rounded-md bg-zinc-950/75 text-zinc-200 hover:bg-zinc-900"
                  title="Select image"
                >
                  {selected ? (
                    <CheckSquare className="w-4 h-4 text-indigo-400" />
                  ) : (
                    <Square className="w-4 h-4" />
                  )}
                </button>
                <div className="absolute top-2 right-2 flex gap-1 opacity-0 group-hover:opacity-100 transition-opacity">
                  <button
                    onClick={() => setInspected(img)}
                    className="p-1.5 rounded-md bg-zinc-950/80 text-zinc-200 hover:bg-zinc-900"
                    title="Inspect metadata"
                  >
                    <Info className="w-3.5 h-3.5" />
                  </button>
                  <button
                    onClick={() => deleteImage(img.id)}
                    className="p-1.5 rounded-md bg-zinc-950/80 text-red-300 hover:bg-red-950"
                    title="Delete image"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                </div>
              </div>

              <div className="p-3 space-y-2">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-xs font-medium text-zinc-200 truncate">
                    {img.original_filename}
                  </span>
                  <span className="text-[11px] text-zinc-500 shrink-0">
                    {img.width}×{img.height}
                  </span>
                </div>
                {img.color_profile ? (
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-1">
                      {img.color_profile.dominant_colors.slice(0, 3).map((d, i) => (
                        <span
                          key={i}
                          title={`${d.hex} (${d.percentage}%)`}
                          className="h-3.5 w-3.5 rounded-sm border border-white/15"
                          style={{ backgroundColor: d.hex }}
                        />
                      ))}
                    </div>
                    <Badge>{img.color_profile.color_category}</Badge>
                  </div>
                ) : (
                  <span className="text-[11px] text-amber-400">Pending analysis</span>
                )}
              </div>
            </Card>
          );
        })}
      </div>

      {/* Metadata Drawer/Modal */}
      {inspected && (
        <div
          className="fixed inset-0 z-50 bg-black/75 backdrop-blur-sm flex items-center justify-center p-4"
          onClick={() => setInspected(null)}
        >
          <Card
            className="max-w-2xl w-full p-6 space-y-4 bg-zinc-900"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="flex items-start justify-between gap-4">
              <div>
                <h3 className="text-base font-semibold text-zinc-100">
                  {inspected.original_filename}
                </h3>
                <p className="text-xs text-zinc-400">
                  {inspected.width}×{inspected.height} • {formatBytes(inspected.file_size)} •{' '}
                  {inspected.mime_type}
                </p>
              </div>
              <Button size="sm" variant="secondary" onClick={() => setInspected(null)}>
                Close
              </Button>
            </div>
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
              <img
                src={api.mediaUrl(inspected.file_url)}
                alt={inspected.original_filename}
                className="rounded-lg w-full max-h-64 object-contain bg-zinc-950"
              />
              {inspected.color_profile && (
                <div className="space-y-3 text-xs">
                  <div className="grid grid-cols-2 gap-2">
                    <div className="p-2 rounded bg-zinc-950">
                      <div className="text-zinc-500">Category</div>
                      <div className="font-medium capitalize">
                        {inspected.color_profile.color_category}
                      </div>
                    </div>
                    <div className="p-2 rounded bg-zinc-950">
                      <div className="text-zinc-500">Temperature</div>
                      <div className="font-medium capitalize">
                        {inspected.color_profile.color_temperature}
                      </div>
                    </div>
                    <div className="p-2 rounded bg-zinc-950">
                      <div className="text-zinc-500">Brightness</div>
                      <div className="font-mono">
                        {(inspected.color_profile.brightness * 100).toFixed(1)}%
                      </div>
                    </div>
                    <div className="p-2 rounded bg-zinc-950">
                      <div className="text-zinc-500">Saturation</div>
                      <div className="font-mono">
                        {(inspected.color_profile.saturation * 100).toFixed(1)}%
                      </div>
                    </div>
                  </div>
                  <div>
                    <div className="text-zinc-400 mb-1.5">Dominant Palette</div>
                    <div className="space-y-1.5">
                      {inspected.color_profile.dominant_colors.map((c, idx) => (
                        <div key={idx} className="flex items-center gap-2">
                          <span
                            className="h-4 w-4 rounded border border-white/15"
                            style={{ backgroundColor: c.hex }}
                          />
                          <span className="font-mono">{c.hex}</span>
                          <span className="text-zinc-500 ml-auto">{c.percentage}%</span>
                        </div>
                      ))}
                    </div>
                  </div>
                </div>
              )}
            </div>
          </Card>
        </div>
      )}
    </div>
  );
}
