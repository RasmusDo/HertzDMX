import { useApp } from "./store";

export function ErrorBar() {
  const error = useApp((s) => s.error);
  if (!error) return null;
  return (
    <div className="error" role="alert">
      {error}
      <button onClick={() => useApp.setState({ error: null })}>Dismiss</button>
    </div>
  );
}
