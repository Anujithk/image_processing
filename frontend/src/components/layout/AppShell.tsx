import React from 'react';
import {
  AlertCircle,
  BarChart3,
  LayoutDashboard,
  Layers,
  Sliders,
  Sparkles,
  Upload,
  X,
} from 'lucide-react';
import { api } from '../../services/api';
import { useAppStore, type WorkspaceTab } from '../../stores/useAppStore';
import { cn } from '../../utils/color';
import { Badge, Button } from '../ui/primitives';

const NAV_ITEMS: { id: WorkspaceTab; label: string; icon: React.ComponentType<{ className?: string }> }[] = [
  { id: 'dashboard', label: 'Dashboard', icon: LayoutDashboard },
  { id: 'upload', label: 'Upload Studio', icon: Upload },
  { id: 'analysis', label: 'Colour Analysis', icon: BarChart3 },
  { id: 'configure', label: 'Shuffle Engine', icon: Sliders },
  { id: 'ai', label: 'AI Prompt', icon: Sparkles },
  { id: 'results', label: 'Result Studio', icon: Layers },
];

export function AppShell({ children }: { children: React.ReactNode }) {
  const { activeTab, setActiveTab, images, health, activeJob, error, clearError } = useAppStore();

  return (
    <div className="min-h-screen bg-zinc-950 text-zinc-100 flex flex-col lg:flex-row">
      {/* Sidebar */}
      <aside className="w-full lg:w-64 border-b lg:border-b-0 lg:border-r border-zinc-800/80 bg-zinc-950/90 flex flex-col shrink-0">
        <div className="p-5 flex items-center justify-between lg:justify-start gap-3 border-b border-zinc-800/70">
          <div className="flex items-center gap-3">
            <div className="h-8 w-8 rounded-lg bg-gradient-to-br from-indigo-500 via-cyan-400 to-amber-400 p-[1px]">
              <div className="h-full w-full rounded-[7px] bg-zinc-950 flex items-center justify-center">
                <span className="h-3 w-3 rounded-full bg-gradient-to-tr from-indigo-400 to-amber-300" />
              </div>
            </div>
            <div>
              <div className="text-sm font-semibold tracking-tight">ChromaShuffle</div>
              <div className="text-[11px] text-zinc-500">AI Colour Arrangement</div>
            </div>
          </div>
          <Badge className="lg:hidden">{images.length} photos</Badge>
        </div>

        <nav className="flex lg:flex-col gap-1 p-3 overflow-x-auto">
          {NAV_ITEMS.map((item) => {
            const Icon = item.icon;
            const active = activeTab === item.id;
            return (
              <button
                key={item.id}
                onClick={() => setActiveTab(item.id)}
                className={cn(
                  'flex items-center gap-2.5 px-3 py-2 rounded-lg text-sm transition-colors whitespace-nowrap',
                  active
                    ? 'bg-zinc-800/90 text-zinc-50 font-medium'
                    : 'text-zinc-400 hover:text-zinc-200 hover:bg-zinc-900',
                )}
              >
                <Icon className="w-4 h-4 shrink-0" />
                <span>{item.label}</span>
              </button>
            );
          })}
        </nav>

        <div className="hidden lg:block mt-auto p-4 border-t border-zinc-800/70 space-y-2 text-xs text-zinc-500">
          <div className="flex items-center justify-between">
            <span>Library</span>
            <span className="text-zinc-200 font-medium">{images.length} photos</span>
          </div>
          <div className="flex items-center justify-between">
            <span>Engine</span>
            <span className="text-emerald-400 font-medium">
              {health ? 'Rust Online' : 'Connecting...'}
            </span>
          </div>
          <div className="flex items-center justify-between">
            <span>LLM Mode</span>
            <span className="text-zinc-300">
              {health?.llm_configured ? 'API Active' : 'Built-in NLP'}
            </span>
          </div>
        </div>
      </aside>

      {/* Main Content */}
      <div className="flex-1 flex flex-col min-w-0">
        {activeJob && (activeJob.status === 'queued' || activeJob.status === 'running') && (
          <div className="bg-indigo-950/50 border-b border-indigo-500/30 px-6 py-2.5 flex items-center justify-between gap-4 text-xs">
            <div className="flex items-center gap-3 flex-1">
              <span className="h-2 w-2 rounded-full bg-indigo-400 animate-pulse" />
              <span className="text-indigo-200 font-medium">
                Analyzing photos ({activeJob.processed}/{activeJob.total})
              </span>
              <div className="flex-1 max-w-xs h-1.5 bg-zinc-800 rounded-full overflow-hidden">
                <div
                  className="h-full bg-indigo-400 transition-all"
                  style={{
                    width: `${activeJob.total > 0 ? Math.round((activeJob.processed / activeJob.total) * 100) : 0}%`,
                  }}
                />
              </div>
            </div>
            <Button
              size="sm"
              variant="ghost"
              onClick={() => api.cancelJob(activeJob.id)}
            >
              Cancel
            </Button>
          </div>
        )}

        {error && (
          <div className="bg-red-950/50 border-b border-red-500/30 px-6 py-2.5 flex items-center justify-between gap-4 text-xs text-red-200">
            <div className="flex items-center gap-2">
              <AlertCircle className="w-4 h-4 text-red-400 shrink-0" />
              <span>{error}</span>
            </div>
            <button onClick={clearError} className="text-red-300 hover:text-white">
              <X className="w-4 h-4" />
            </button>
          </div>
        )}

        <main className="flex-1 p-5 sm:p-8 max-w-7xl w-full mx-auto">{children}</main>
      </div>
    </div>
  );
}
