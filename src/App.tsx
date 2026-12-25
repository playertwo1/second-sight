/**
 * Tela inicial mínima de S01: apenas o estado OFF.
 * Nenhuma coleta é iniciada aqui; a UI não concede permissão (o PolicyEngine em Rust é a autoridade, S02).
 */
export default function App() {
  return (
    <main className="flex min-h-screen flex-col items-center justify-center gap-6 bg-zinc-900 p-8 text-zinc-100">
      <header className="text-center">
        <h1 className="text-3xl font-semibold tracking-tight">Second Sight</h1>
      </header>

      <section
        aria-labelledby="estado-coleta-titulo"
        className="rounded-xl border border-zinc-700 bg-zinc-800 px-6 py-4 text-center"
      >
        <p id="estado-coleta-titulo" className="text-xs uppercase tracking-widest text-zinc-400">
          Estado da coleta
        </p>
        <p data-testid="estado-coleta" className="mt-1 text-2xl font-bold text-zinc-100">
          OFF
        </p>
      </section>

      <p role="status" className="max-w-md text-center text-sm text-zinc-300">
        Nenhuma coleta está ativa. Nada é observado nem gravado enquanto o estado estiver em OFF.
      </p>
    </main>
  );
}
