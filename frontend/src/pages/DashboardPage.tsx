import { ArrowRight, Bookmark, Image as ImageIcon, Layers, Sparkles, Upload } from 'lucide-react';
import { api } from '../services/api';
import { useAppStore } from '../stores/useAppStore';
import { Badge, Button, Card, SectionTitle } from '../components/ui/primitives';

export function DashboardPage() {
  const {
    images,
    palette,
    presets,
    sessions,
    setActiveTab,
    setFullConfig,
    setCurrentSession,
  } = useAppStore();

  const recentImages = images.slice(0, 8);

  return (
    <div className="space-y-8">
      <SectionTitle
        title="Studio Overview"
        subtitle="Perceptual CIELAB colour intelligence & mathematical sequence optimization"
        action={
          <div className="flex items-center gap-2.5">
            <Button variant="secondary" onClick={() => setActiveTab('upload')}>
              <Upload className="w-4 h-4" />
              Upload Photos
            </Button>
            <Button onClick={() => setActiveTab('configure')}>
              <Sparkles className="w-4 h-4" />
              Start New Shuffle
            </Button>
          </div>
        }
      />

      {/* KPI Row */}
      <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-4">
        <Card className="p-5">
          <div className="text-xs font-medium text-zinc-400">Total Uploaded Photos</div>
          <div className="mt-2 text-3xl font-semibold tracking-tight">{images.length}</div>
          <div className="mt-1 text-xs text-zinc-500">
            {palette?.total_analyzed ?? 0} colour-profiled
          </div>
        </Card>
        <Card className="p-5">
          <div className="text-xs font-medium text-zinc-400">Saved Presets</div>
          <div className="mt-2 text-3xl font-semibold tracking-tight">{presets.length}</div>
          <div className="mt-1 text-xs text-zinc-500">Reusable arrangement rules</div>
        </Card>
        <Card className="p-5">
          <div className="text-xs font-medium text-zinc-400">Shuffle Sessions</div>
          <div className="mt-2 text-3xl font-semibold tracking-tight">{sessions.length}</div>
          <div className="mt-1 text-xs text-zinc-500">Saved sequence experiments</div>
        </Card>
        <Card className="p-5">
          <div className="text-xs font-medium text-zinc-400">Top Palette Swatches</div>
          <div className="mt-3 flex items-center gap-1.5">
            {(palette?.palette_colors ?? []).slice(0, 6).map((c, idx) => (
              <span
                key={idx}
                title={`${c.hex} (${c.percentage}%)`}
                className="h-6 w-6 rounded-md border border-white/10"
                style={{ backgroundColor: c.hex }}
              />
            ))}
            {(!palette || palette.palette_colors.length === 0) && (
              <span className="text-xs text-zinc-500">Upload photos to extract palette</span>
            )}
          </div>
        </Card>
      </div>

      {/* Recent Photos */}
      <div className="space-y-3">
        <div className="flex items-center justify-between">
          <h2 className="text-sm font-semibold text-zinc-200 flex items-center gap-2">
            <ImageIcon className="w-4 h-4 text-zinc-400" />
            Recently Processed Photos
          </h2>
          <Button variant="ghost" size="sm" onClick={() => setActiveTab('upload')}>
            Manage all <ArrowRight className="w-3.5 h-3.5" />
          </Button>
        </div>

        {recentImages.length === 0 ? (
          <Card className="p-10 text-center space-y-3">
            <p className="text-sm text-zinc-400">
              Your workspace is empty. Upload photographs to extract dominant colours, CIELAB profiles, and generate intelligent arrangements.
            </p>
            <Button onClick={() => setActiveTab('upload')}>
              <Upload className="w-4 h-4" /> Go to Upload Studio
            </Button>
          </Card>
        ) : (
          <div className="grid grid-cols-2 sm:grid-cols-4 lg:grid-cols-8 gap-3">
            {recentImages.map((img) => (
              <Card key={img.id} className="overflow-hidden group">
                <div className="aspect-square bg-zinc-950 relative overflow-hidden">
                  <img
                    src={api.mediaUrl(img.thumbnail_url)}
                    alt={img.original_filename}
                    className="h-full w-full object-cover group-hover:scale-105 transition-transform duration-300"
                    loading="lazy"
                  />
                </div>
                <div className="p-2 flex items-center justify-between gap-1">
                  <span className="text-[11px] text-zinc-400 truncate">
                    {img.original_filename}
                  </span>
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
      </div>

      {/* Recent Results & Saved Presets */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
        <Card className="p-5 space-y-4">
          <div className="flex items-center justify-between">
            <h2 className="text-sm font-semibold text-zinc-200 flex items-center gap-2">
              <Layers className="w-4 h-4 text-zinc-400" />
              Recent Shuffle Results
            </h2>
          </div>
          {sessions.length === 0 ? (
            <p className="text-xs text-zinc-500">No shuffle sessions yet.</p>
          ) : (
            <div className="space-y-2.5">
              {sessions.slice(0, 5).map((s) => (
                <div
                  key={s.session.id}
                  onClick={() => {
                    setCurrentSession(s, 0);
                    setActiveTab('results');
                  }}
                  className="p-3 rounded-lg border border-zinc-800/80 bg-zinc-950/60 hover:border-zinc-700 cursor-pointer transition-colors space-y-2"
                >
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-2">
                      <Badge>{s.session.shuffle_mode}</Badge>
                      <span className="text-xs text-zinc-300 truncate max-w-[200px]">
                        {s.session.prompt || 'Manual Configuration'}
                      </span>
                    </div>
                    <span className="text-xs font-mono text-emerald-400">
                      {s.session.optimization_score.toFixed(1)}/100
                    </span>
                  </div>
                  {s.results[0]?.result_metadata.color_ribbon.length > 0 && (
                    <div className="flex h-2 rounded overflow-hidden">
                      {s.results[0].result_metadata.color_ribbon.slice(0, 40).map((hex, i) => (
                        <div key={i} className="flex-1" style={{ backgroundColor: hex }} />
                      ))}
                    </div>
                  )}
                </div>
              ))}
            </div>
          )}
        </Card>

        <Card className="p-5 space-y-4">
          <div className="flex items-center justify-between">
            <h2 className="text-sm font-semibold text-zinc-200 flex items-center gap-2">
              <Bookmark className="w-4 h-4 text-zinc-400" />
              Saved Shuffle Presets
            </h2>
            <Button variant="ghost" size="sm" onClick={() => setActiveTab('configure')}>
              Configure
            </Button>
          </div>
          {presets.length === 0 ? (
            <p className="text-xs text-zinc-500">
              Save any configuration in the Shuffle Engine to reuse it here.
            </p>
          ) : (
            <div className="space-y-2">
              {presets.map((p) => (
                <div
                  key={p.id}
                  className="p-3 rounded-lg border border-zinc-800/80 bg-zinc-950/60 flex items-center justify-between gap-3"
                >
                  <div>
                    <div className="text-sm font-medium text-zinc-200">{p.name}</div>
                    <div className="text-xs text-zinc-500">Mode: {p.configuration.shuffle_mode}</div>
                  </div>
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={() => {
                      setFullConfig(p.configuration);
                      setActiveTab('configure');
                    }}
                  >
                    Load
                  </Button>
                </div>
              ))}
            </div>
          )}
        </Card>
      </div>
    </div>
  );
}
