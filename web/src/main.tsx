import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { App } from './App.tsx'
import './index.css'

const root = document.getElementById('root')
if (!root) throw new Error('index.html has no #root element')

const queryClient = new QueryClient({
  defaultOptions: {
    // Coming back to the tab reloads the diff, so it shows the working tree as it is now.
    queries: { refetchOnWindowFocus: true, retry: false, staleTime: 0 },
  },
})

createRoot(root).render(
  <StrictMode>
    <QueryClientProvider client={queryClient}>
      <App />
    </QueryClientProvider>
  </StrictMode>,
)
