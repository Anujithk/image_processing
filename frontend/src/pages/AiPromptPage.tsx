import { useState } from 'react';
import { AlertTriangle, CheckCircle2, Play, Sparkles, Wand2 } from 'lucide-react';
import { api } from '../services/api';
import { useAppStore } from '../stores/useAppStore';
import type { AiInterpretResponse, ShuffleConfiguration } from '../types/api';
import { Badge, Button, Card, SectionTitle } from '../components/ui/primitives';

const SAMPLE_PROMPTS = [
  'Arrange all photos from dark blue to light blue.',
  'Create a calm aesthetic photo arrangement using pastel colours.',
  'Start with cool colours and gradually transition to warm colours.',
  'Arrange photos with a cinematic dark aesthetic.',
  'Create a rainbow colour sequence.',
  'Avoid highly saturated photographs.',
  'Create a minimal arrangement with neutral colours.',
];

export function AiPromptPage() {
  const { setFullConfig, setCurrentSession, setActiveTab, images } = useAppStore();
  const [prompt, setPrompt] = useState('');
  const [interpretation, setInterpretation] = useState<AiInterpretResponse | null>(null);
  const [editableJson, setEditableJson] = useState('');
  const [jsonError, setJsonError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const handleInterpret = async () => {
    if (!prompt.trim()) return;
    setBusy(true);
    setJsonError(null);
    try {
      const res = await api.interpretAiPrompt(prompt);
      setInterpretation(res);
      setEditableJson(JSON.stringify(res.configuration, null, 2));
    } catch (e) {
      setJsonError(e instanceof Error ? e.message : 'Interpretation failed');
    } finally {
      setBusy(false);
    }
  };

  const handleExecute = async () => {
    setBusy(true);
    setJsonError(null);
    try {
      let overrideCfg: ShuffleConfiguration | undefined;
      if (editableJson.trim()) {
        overrideCfg = JSON.parse(editableJson) as ShuffleConfiguration;
      }
      const res = await api.runAiShuffle({
        prompt: prompt || 'Gradient smooth arrangement',
        override_configuration: overrideCfg,
      });
      setInterpretation(res.interpretation);
      setFullConfig(res.interpretation.configuration);
      setCurrentSession(res.shuffle, 0);
      setActiveTab('results');
    } catch (e) {
      setJsonError(e instanceof Error ? e.message : 'Failed to execute AI shuffle');
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="space-y-6">
      <SectionTitle
        title="AI Prompt Workspace"
        subtitle="Describe your desired visual flow in natural language; the AI translates preferences into verified Rust engine parameters"
      />

      <Card className="p-6 space-y-4">
        <textarea
          rows={3}
          value={prompt}
          onChange={(e) => setPrompt(e.target.value)}
          placeholder="Describe how you want your photographs arranged..."
          className="w-full rounded-xl border border-zinc-800 bg-zinc-950 px-4 py-3 text-sm text-zinc-100 placeholder:text-zinc-500 focus:outline-none focus:ring-2 focus:ring-indigo-500/40"
        />

        <div className="flex flex-wrap gap-2">
          {SAMPLE_PROMPTS.map((sample) => (
            <button
              key={sample}
              onClick={() => setPrompt(sample)}
              className="px-2.5 py-1 rounded-lg border border-zinc-800 bg-zinc-950/70 text-xs text-zinc-400 hover:text-zinc-100 hover:border-zinc-700 transition-colors"
            >
              {sample}
            </button>
          ))}
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3 pt-2">
          <span className="text-xs text-zinc-500">
            The LLM never guesses image colours—actual CIELAB profiles come strictly from the Rust image engine.
          </span>
          <div className="flex items-center gap-2.5">
            <Button
              variant="secondary"
              onClick={handleInterpret}
              disabled={busy || !prompt.trim()}
            >
              <Wand2 className="w-4 h-4" />
              Generate Config Preview
            </Button>
            <Button
              onClick={handleExecute}
              disabled={busy || images.length === 0}
            >
              <Play className="w-4 h-4" />
              {busy ? 'Running...' : 'Execute AI Shuffle'}
            </Button>
          </div>
        </div>
      </Card>

      {jsonError && (
        <Card className="p-4 border-red-500/40 bg-red-950/30 text-xs text-red-200 flex items-center gap-2">
          <AlertTriangle className="w-4 h-4 text-red-400" />
          <span>{jsonError}</span>
        </Card>
      )}

      {interpretation && (
        <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
          <Card className="p-5 space-y-4">
            <div className="flex items-center justify-between">
              <h3 className="text-sm font-semibold text-zinc-200 flex items-center gap-2">
                <Sparkles className="w-4 h-4 text-indigo-400" />
                Interpreted Preferences
              </h3>
              <Badge>
                {interpretation.used_fallback ? 'Built-in NLP Engine' : interpretation.provider_used}
              </Badge>
            </div>
            <p className="text-xs text-zinc-300 leading-relaxed">{interpretation.explanation}</p>

            {interpretation.warnings.length > 0 && (
              <div className="p-3 rounded-lg bg-amber-950/30 border border-amber-500/30 space-y-1 text-xs text-amber-200">
                {interpretation.warnings.map((w, i) => (
                  <div key={i}>• {w}</div>
                ))}
              </div>
            )}

            <div className="flex items-center gap-2 text-xs text-emerald-400">
              <CheckCircle2 className="w-4 h-4" />
              <span>Validated against Rust ShuffleConfiguration schema</span>
            </div>

            <Button
              variant="secondary"
              size="sm"
              onClick={() => {
                try {
                  const cfg = JSON.parse(editableJson) as ShuffleConfiguration;
                  setFullConfig(cfg);
                  setActiveTab('configure');
                } catch {
                  setJsonError('Invalid JSON in editor');
                }
              }}
            >
              Open in Manual Configurator
            </Button>
          </Card>

          <Card className="p-5 space-y-3">
            <div className="flex items-center justify-between">
              <h3 className="text-sm font-semibold text-zinc-200">
                Structured Configuration JSON (Editable)
              </h3>
              <span className="text-[11px] text-zinc-500">Modify before executing</span>
            </div>
            <textarea
              rows={14}
              value={editableJson}
              onChange={(e) => setEditableJson(e.target.value)}
              className="w-full rounded-lg border border-zinc-800 bg-zinc-950 p-3 font-mono text-xs text-zinc-200 focus:outline-none focus:ring-2 focus:ring-indigo-500/40"
            />
          </Card>
        </div>
      )}
    </div>
  );
}
