import { useState } from 'react';
import { api } from '../services/api';
import { useAppStore } from '../stores/useAppStore';
import type { ColorCategory } from '../types/api';
import { CATEGORY_SWATCH } from '../utils/color';
import { Badge, Card, SectionTitle } from '../components/ui/primitives';

export function ColorAnalysisPage() {
  const { images, palette } = useAppStore();
  const [selectedCategory, setSelectedCategory] = useState<ColorCategory | 'all'>('all');

  const analyzed = images.filter((i) => i.color_profile !== null);
  const filtered =
    selectedCategory === 'all'
      ? analyzed
      : analyzed.filter((i) => i.color_profile?.color_category === selectedCategory);

  const maxBright = Math.max(1, ...(palette?.brightness_histogram ?? [1]));
  const maxSat = Math.max(1, ...(palette?.saturation_histogram ?? [1]));

  return (
    <div className="space-y-8">
      <SectionTitle
        title="Colour Analysis Dashboard"
        subtitle="Global dominant colour palette, CIELAB distributions, brightness & saturation profiles"
      />

      {/* Global Palette */}
      <Card className="p-5 space-y-4">
        <div className="flex items-center justify-between">
          <h2 className="text-sm font-semibold text-zinc-200">Collection Dominant Palette</h2>
          <span className="text-xs text-zinc-400">
            {palette?.total_analyzed ?? 0} analyzed photographs
          </span>
        </div>

        {palette && palette.palette_colors.length > 0 ? (
          <div className="space-y-3">
            <div className="flex h-10 rounded-xl overflow-hidden border border-zinc-800">
              {palette.palette_colors.map((c, idx) => (
                <div
                  key={idx}
                  title={`${c.hex} (${c.percentage}%)`}
                  style={{
                    backgroundColor: c.hex,
                    width: `${Math.max(c.percentage, 3)}%`,
                  }}
                />
              ))}
            </div>
            <div className="flex flex-wrap gap-2">
              {palette.palette_colors.map((c, idx) => (
                <div
                  key={idx}
                  className="flex items-center gap-2 px-2.5 py-1.5 rounded-lg bg-zinc-950 border border-zinc-800 text-xs"
                >
                  <span
                    className="h-3.5 w-3.5 rounded-sm border border-white/15"
                    style={{ backgroundColor: c.hex }}
                  />
                  <span className="font-mono text-zinc-200">{c.hex}</span>
                  <span className="text-zinc-500">{c.percentage}%</span>
                </div>
              ))}
            </div>
          </div>
        ) : (
          <p className="text-xs text-zinc-500">Upload photos to compute palette statistics.</p>
        )}
      </Card>

      {/* Distributions */}
      <div className="grid grid-cols-1 lg:grid-cols-3 gap-5">
        <Card className="p-5 space-y-4">
          <h3 className="text-sm font-semibold text-zinc-200">Temperature Balance</h3>
          <div className="space-y-3 text-xs">
            {[
              { label: 'Warm', count: palette?.temperature_counts.warm ?? 0, color: 'bg-amber-500' },
              { label: 'Cool', count: palette?.temperature_counts.cool ?? 0, color: 'bg-cyan-500' },
              { label: 'Neutral', count: palette?.temperature_counts.neutral ?? 0, color: 'bg-zinc-400' },
            ].map((row) => {
              const total = Math.max(1, palette?.total_analyzed ?? 1);
              const pct = Math.round((row.count / total) * 100);
              return (
                <div key={row.label} className="space-y-1">
                  <div className="flex justify-between text-zinc-300">
                    <span>{row.label}</span>
                    <span>
                      {row.count} ({pct}%)
                    </span>
                  </div>
                  <div className="h-2 rounded-full bg-zinc-800 overflow-hidden">
                    <div className={`h-full ${row.color}`} style={{ width: `${pct}%` }} />
                  </div>
                </div>
              );
            })}
          </div>
        </Card>

        <Card className="p-5 space-y-4">
          <h3 className="text-sm font-semibold text-zinc-200">Brightness Distribution</h3>
          <div className="h-32 flex items-end gap-1.5 pt-4">
            {(palette?.brightness_histogram ?? Array(10).fill(0)).map((cnt, i) => (
              <div key={i} className="flex-1 flex flex-col items-center gap-1 h-full justify-end">
                <div
                  className="w-full rounded-t bg-zinc-200/80 transition-all"
                  style={{ height: `${Math.max(4, (cnt / maxBright) * 100)}%` }}
                  title={`Bin ${i * 10}-${(i + 1) * 10}%: ${cnt} images`}
                />
                <span className="text-[10px] text-zinc-500">{i * 10}</span>
              </div>
            ))}
          </div>
        </Card>

        <Card className="p-5 space-y-4">
          <h3 className="text-sm font-semibold text-zinc-200">Saturation Distribution</h3>
          <div className="h-32 flex items-end gap-1.5 pt-4">
            {(palette?.saturation_histogram ?? Array(10).fill(0)).map((cnt, i) => (
              <div key={i} className="flex-1 flex flex-col items-center gap-1 h-full justify-end">
                <div
                  className="w-full rounded-t bg-indigo-400/80 transition-all"
                  style={{ height: `${Math.max(4, (cnt / maxSat) * 100)}%` }}
                  title={`Bin ${i * 10}-${(i + 1) * 10}%: ${cnt} images`}
                />
                <span className="text-[10px] text-zinc-500">{i * 10}</span>
              </div>
            ))}
          </div>
        </Card>
      </div>

      {/* Category Filter */}
      <div className="space-y-4">
        <div className="flex flex-wrap items-center gap-2">
          <button
            onClick={() => setSelectedCategory('all')}
            className={`px-3 py-1.5 rounded-lg text-xs border transition-colors ${
              selectedCategory === 'all'
                ? 'bg-zinc-100 text-zinc-950 border-zinc-100 font-medium'
                : 'border-zinc-800 text-zinc-400 hover:text-zinc-200'
            }`}
          >
            All ({analyzed.length})
          </button>
          {(palette?.category_counts ?? []).map((cat) => (
            <button
              key={cat.category}
              onClick={() => setSelectedCategory(cat.category)}
              className={`px-3 py-1.5 rounded-lg text-xs border flex items-center gap-1.5 transition-colors capitalize ${
                selectedCategory === cat.category
                  ? 'bg-zinc-100 text-zinc-950 border-zinc-100 font-medium'
                  : 'border-zinc-800 text-zinc-300 hover:border-zinc-700'
              }`}
            >
              <span
                className="h-2.5 w-2.5 rounded-full border border-white/20"
                style={{ backgroundColor: CATEGORY_SWATCH[cat.category] }}
              />
              {cat.category} ({cat.count})
            </button>
          ))}
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
          {filtered.map((img) => {
            const p = img.color_profile!;
            return (
              <Card key={img.id} className="p-4 flex gap-4 items-center">
                <img
                  src={api.mediaUrl(img.thumbnail_url)}
                  alt={img.original_filename}
                  className="h-20 w-20 rounded-lg object-cover shrink-0 bg-zinc-950"
                />
                <div className="min-w-0 flex-1 space-y-2">
                  <div className="flex items-center justify-between gap-2">
                    <div className="text-xs font-medium text-zinc-200 truncate">
                      {img.original_filename}
                    </div>
                    <Badge className="capitalize">{p.color_category}</Badge>
                  </div>
                  <div className="flex items-center gap-1.5">
                    {p.dominant_colors.map((d, i) => (
                      <span
                        key={i}
                        title={`${d.hex} (${d.percentage}%)`}
                        className="h-4 flex-1 rounded border border-white/10"
                        style={{ backgroundColor: d.hex }}
                      />
                    ))}
                  </div>
                  <div className="flex items-center gap-3 text-[11px] text-zinc-400">
                    <span>B: {Math.round(p.brightness * 100)}%</span>
                    <span>S: {Math.round(p.saturation * 100)}%</span>
                    <span>H: {Math.round(p.hue)}°</span>
                    <span className="capitalize">{p.color_temperature}</span>
                  </div>
                </div>
              </Card>
            );
          })}
        </div>
      </div>
    </div>
  );
}
