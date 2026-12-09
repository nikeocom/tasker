import { FormEvent, useState } from "react";

interface Props {
  onCreate: (name: string) => Promise<void>;
}

export function ProjectComposer({ onCreate }: Props) {
  const [name, setName] = useState("");
  const [pending, setPending] = useState(false);

  async function submit(event: FormEvent) {
    event.preventDefault();
    const next = name.trim();
    if (!next || pending) return;
    setPending(true);
    try {
      await onCreate(next);
      setName("");
    } finally {
      setPending(false);
    }
  }

  return (
    <form className="composer" onSubmit={submit}>
      <input
        value={name}
        onChange={(event) => setName(event.target.value)}
        placeholder="Название проекта"
        aria-label="Название проекта"
        autoFocus
        maxLength={120}
      />
      <button type="submit" disabled={pending || name.trim() === ""}>
        Создать
      </button>
    </form>
  );
}
