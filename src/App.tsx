export default function App() {
  return (
    <div className="flex min-h-screen flex-col">
      <header className="border-b border-edge bg-panel px-6 py-4">
        <h1 className="text-lg font-semibold">LoL Clip Recorder</h1>
      </header>
      <main className="flex flex-1 items-center justify-center p-6">
        <p className="rounded-lg border border-edge bg-panel px-6 py-4 text-slate-400">
          Brak nagranych meczów.
        </p>
      </main>
    </div>
  );
}
