import { useEffect } from 'react';
import { AppShell } from './components/layout/AppShell';
import { AiPromptPage } from './pages/AiPromptPage';
import { ColorAnalysisPage } from './pages/ColorAnalysisPage';
import { DashboardPage } from './pages/DashboardPage';
import { ResultWorkspacePage } from './pages/ResultWorkspacePage';
import { ShuffleConfigPage } from './pages/ShuffleConfigPage';
import { UploadWorkspacePage } from './pages/UploadWorkspacePage';
import { useAppStore } from './stores/useAppStore';

export function App() {
  const { activeTab, refreshAll } = useAppStore();

  useEffect(() => {
    void refreshAll();
  }, [refreshAll]);

  return (
    <AppShell>
      {activeTab === 'dashboard' && <DashboardPage />}
      {activeTab === 'upload' && <UploadWorkspacePage />}
      {activeTab === 'analysis' && <ColorAnalysisPage />}
      {activeTab === 'configure' && <ShuffleConfigPage />}
      {activeTab === 'ai' && <AiPromptPage />}
      {activeTab === 'results' && <ResultWorkspacePage />}
    </AppShell>
  );
}

export default App;
