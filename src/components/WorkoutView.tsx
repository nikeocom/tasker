import { FormEvent, useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import { createPortal } from "react-dom";
import { DAYS, type Exercise, type ExerciseTemplate, type MuscleProgress, type PastWeek, type WorkoutBoard } from "../types";

interface Props {
  workout: WorkoutBoard;
  onTarget: (muscle: string, weeklySets: number) => Promise<void>;
  onCreateMuscle: (name: string) => Promise<void>;
  onDeleteMuscle: (name: string) => Promise<void>;
  onCreateTemplate: (name: string, muscle: string, sets: number, weight: string) => Promise<void>;
  onUpdateTemplate: (id: string, name: string, muscle: string, sets: number, weight: string) => Promise<void>;
  onDeleteTemplate: (id: string) => Promise<void>;
  onSchedule: (id: string, day: number) => Promise<void>;
  onMove: (id: string, day: number) => Promise<void>;
  onHabit: (day: number, kind: "walked" | "overate", done: boolean) => Promise<void>;
  onDone: (id: string, done: boolean) => Promise<void>;
  onDelete: (id: string) => Promise<void>;
  onResetWeek: () => Promise<void>;
}

export function WorkoutView(props: Props) {
  const [name, setName] = useState("");
  const [muscle, setMuscle] = useState("");
  const [sets, setSets] = useState("4");
  const [weight, setWeight] = useState("");
  const [groupName, setGroupName] = useState("");
  const [pending, setPending] = useState(false);
  const [pendingGroup, setPendingGroup] = useState(false);
  const [confirmReset, setConfirmReset] = useState(false);
  const [dropDay, setDropDay] = useState<number | null>(null);
  const [now, setNow] = useState(() => new Date());
  const week = currentWeek(now);
  useEffect(() => {
    const timer = window.setInterval(() => setNow(new Date()), 60_000);
    return () => window.clearInterval(timer);
  }, []);

  const scheduledSets = new Map<string, number>();
  for (const exercise of props.workout.exercises) {
    scheduledSets.set(exercise.muscle, (scheduledSets.get(exercise.muscle) ?? 0) + exercise.sets);
  }
  const habits = props.workout.habits ?? [];
  const walkedDays = habits.filter((habit) => habit.walked).length;
  const overateDays = habits.filter((habit) => habit.overate).length;
  const shortfalls = props.workout.muscles.flatMap((item) => {
    if (item.weeklySets <= 0) return [];
    const left = item.weeklySets - (scheduledSets.get(item.muscle) ?? 0);
    return left > 0 ? [{ muscle: item.muscle, left }] : [];
  });
  const hasTargets = props.workout.muscles.some((item) => item.weeklySets > 0);
  const muscles = props.workout.muscles.map((item) => item.muscle);
  const selectedMuscle = muscles.includes(muscle) ? muscle : muscles[0] ?? "";

  async function addTemplate(event: FormEvent) {
    event.preventDefault();
    const parsedSets = Number(sets);
    if (pending || name.trim() === "" || weight.trim() === "" || selectedMuscle === "" || !Number.isInteger(parsedSets)) return;
    setPending(true);
    try {
      await props.onCreateTemplate(name, selectedMuscle, parsedSets, weight);
      setName("");
      setWeight("");
    } catch {
      // The banner already shows the reason.
    } finally {
      setPending(false);
    }
  }

  async function addGroup(event: FormEvent) {
    event.preventDefault();
    if (pendingGroup || groupName.trim() === "") return;
    setPendingGroup(true);
    try {
      await props.onCreateMuscle(groupName);
      setGroupName("");
    } catch {
      // The banner already shows the reason.
    } finally {
      setPendingGroup(false);
    }
  }

  return (
    <div className="workout">
      <div className="workout-summary">
        <div className="lifetime">
          <strong>За всё время</strong>
          <ul>
            {props.workout.muscles.map((item) => (
              <li key={item.muscle}>
                <span>{item.muscle}</span>
                <b>{item.totalSets}</b>
              </li>
            ))}
          </ul>
        </div>
        {confirmReset ? (
          <span className="confirm-delete">
            <span>Сохранить неделю и начать новую?</span>
            <button type="button" className="quiet" onClick={() => void props.onResetWeek().then(() => setConfirmReset(false))}>
              Закрыть
            </button>
            <button type="button" className="quiet" onClick={() => setConfirmReset(false)}>
              Отмена
            </button>
          </span>
        ) : (
          <button type="button" className="quiet" onClick={() => setConfirmReset(true)}>
            Новая неделя
          </button>
        )}
      </div>

      <details className="workout-fold">
        <summary>Группы мышц</summary>
        <div className="fold-body">
          <div className="muscle-grid">
            {props.workout.muscles.map((item) => (
              <MuscleCard key={item.muscle} item={item} onTarget={props.onTarget} onDelete={props.onDeleteMuscle} />
            ))}
          </div>
          <form className="muscle-add" onSubmit={(event) => void addGroup(event)}>
            <input
              value={groupName}
              onChange={(event) => setGroupName(event.target.value)}
              placeholder="Новая группа мышц"
              aria-label="Новая группа мышц"
              maxLength={40}
            />
            <button type="submit" disabled={pendingGroup || groupName.trim() === ""}>
              Добавить группу
            </button>
          </form>
        </div>
      </details>

      <details className="workout-fold">
        <summary>Шаблоны</summary>
        <div className="fold-body">
          <p>В день попадает копия. Вес и подходы меняются здесь, в шаблоне.</p>
          <form className="template-composer" onSubmit={(event) => void addTemplate(event)}>
            <input
              value={name}
              onChange={(event) => setName(event.target.value)}
              placeholder="Упражнение"
              aria-label="Название упражнения"
              maxLength={80}
            />
            <select aria-label="Группа мышц" value={selectedMuscle} onChange={(event) => setMuscle(event.target.value)}>
              {muscles.map((entry) => (
                <option key={entry} value={entry}>
                  {entry}
                </option>
              ))}
            </select>
            <input
              className="sets"
              value={sets}
              onChange={(event) => setSets(event.target.value)}
              inputMode="numeric"
              aria-label="Количество подходов"
            />
            <input
              className="weight"
              value={weight}
              onChange={(event) => setWeight(event.target.value)}
              placeholder="Вес"
              aria-label="Вес"
              inputMode="decimal"
            />
            <button type="submit" disabled={pending || name.trim() === "" || weight.trim() === "" || selectedMuscle === ""}>
              В шаблоны
            </button>
          </form>
          <div className="template-grid">
            {props.workout.templates.map((template) => (
              <TemplateTile
                key={template.id}
                template={template}
                muscles={props.workout.muscles}
                onUpdate={props.onUpdateTemplate}
                onDelete={props.onDeleteTemplate}
                onSchedule={props.onSchedule}
              />
            ))}
          </div>
        </div>
      </details>

      <details className="weight-progress">
        <summary>Прогресс</summary>
        <ul className="habit-progress">
          <li>
            <span>Ходьба</span>
            <b>
              {walkedDays} из 7 · {walkedDays === 7 ? "каждый день" : "не каждый день"}
            </b>
          </li>
          <li>
            <span>Переедания</span>
            <b>{overateDays}</b>
          </li>
        </ul>
        {props.workout.templates.length === 0 ? <p>Здесь будет первый вес и текущий, когда появятся шаблоны.</p> : null}
        <ul>
          {props.workout.templates.map((template) => {
            const delta = Math.round((template.weight - template.startWeight) * 100) / 100;
            return (
              <li key={template.id}>
                <span>{template.name}</span>
                <span>
                  {formatWeight(template.startWeight)} → {formatWeight(template.weight)} кг
                </span>
                <b className={delta > 0 ? "up" : delta < 0 ? "down" : ""}>{formatDelta(delta)}</b>
              </li>
            );
          })}
        </ul>
      </details>

      <div className="week-block">
        <p className="week-caption">{formatWeekRange(week)}</p>
        {hasTargets ? (
          <div className="week-shortfall">
            {shortfalls.length === 0 ? (
              <span>Все группы расписаны</span>
            ) : (
              shortfalls.map((item) => (
                <span key={item.muscle} className="shortfall">
                  {item.muscle}
                  <b>−{item.left}</b>
                </span>
              ))
            )}
          </div>
        ) : null}
        <div className="week">
          {DAYS.map((entry) => {
            const exercises = props.workout.exercises.filter((exercise) => exercise.day === entry.id);
            const date = week[entry.id];
            const today = isSameDay(date, now);
            const todayIndex = (now.getDay() + 6) % 7;
            return (
              <section
                key={entry.id}
                data-day={entry.id}
                className={["day", today ? "today" : "", dropDay === entry.id ? "drop" : ""].filter(Boolean).join(" ")}
              >
                <header>
                  <span>
                    {entry.label}
                    <small>
                      {date.getDate()} {MONTHS_SHORT[date.getMonth()]}
                    </small>
                  </span>
                  <b>{exercises.reduce((sum, exercise) => sum + (exercise.done ? exercise.sets : 0), 0)}</b>
                </header>
                <HabitRow
                  label="1 час ходьбы"
                  checked={habits.find((habit) => habit.day === entry.id)?.walked ?? false}
                  tone="walked"
                  onChange={(done) => void props.onHabit(entry.id, "walked", done)}
                />
                <HabitRow
                  label="Переедание"
                  checked={habits.find((habit) => habit.day === entry.id)?.overate ?? false}
                  tone="overate"
                  onChange={(done) => void props.onHabit(entry.id, "overate", done)}
                />
                {exercises.map((exercise) => (
                  <ExerciseCard
                    key={exercise.id}
                    exercise={exercise}
                    missed={!exercise.done && entry.id < todayIndex}
                    onDone={props.onDone}
                    onDelete={props.onDelete}
                    onHover={setDropDay}
                    onDropDay={(day) => {
                      setDropDay(null);
                      if (exercise.day !== day) void props.onMove(exercise.id, day);
                    }}
                  />
                ))}
              </section>
            );
          })}
        </div>
      </div>

      {(props.workout.pastWeeks ?? []).length > 0 ? (
        <div className="past-weeks">
          {props.workout.pastWeeks.map((past) => (
            <PastWeekCard key={past.id} week={past} />
          ))}
        </div>
      ) : null}
    </div>
  );
}

function MuscleCard({
  item,
  onTarget,
  onDelete,
}: {
  item: MuscleProgress;
  onTarget: Props["onTarget"];
  onDelete: Props["onDeleteMuscle"];
}) {
  const [confirmDelete, setConfirmDelete] = useState(false);
  const reached = item.weeklySets > 0 && item.doneSets >= item.weeklySets;
  return (
    <div className={reached ? "muscle reached" : "muscle"}>
      <div className="muscle-head">
        <span>{item.muscle}</span>
        {confirmDelete ? (
          <button type="button" className="quiet danger tiny" onClick={() => void onDelete(item.muscle)}>
            Удалить
          </button>
        ) : (
          <button type="button" className="quiet danger tiny" aria-label={`Удалить ${item.muscle}`} onClick={() => setConfirmDelete(true)}>
            ×
          </button>
        )}
      </div>
      <b>
        {item.doneSets}
        <span>/{item.weeklySets}</span>
      </b>
      <input
        type="number"
        min={0}
        max={300}
        aria-label={`Подходов в неделю: ${item.muscle}`}
        defaultValue={item.weeklySets}
        key={`${item.muscle}-${item.weeklySets}`}
        onBlur={(event) => {
          const next = Number(event.target.value);
          if (Number.isInteger(next) && next !== item.weeklySets) void onTarget(item.muscle, next);
        }}
      />
    </div>
  );
}

function TemplateTile({
  template,
  muscles,
  onUpdate,
  onDelete,
  onSchedule,
}: {
  template: ExerciseTemplate;
  muscles: MuscleProgress[];
  onUpdate: Props["onUpdateTemplate"];
  onDelete: Props["onDeleteTemplate"];
  onSchedule: Props["onSchedule"];
}) {
  const [day, setDay] = useState(() => (new Date().getDay() + 6) % 7);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const delta = Math.round((template.weight - template.startWeight) * 100) / 100;
  const options = muscles.some((item) => item.muscle === template.muscle)
    ? muscles
    : [...muscles, { muscle: template.muscle, weeklySets: 0, doneSets: 0, totalSets: 0 }];

  function save(patch: Partial<Pick<ExerciseTemplate, "name" | "muscle" | "sets" | "weight">>) {
    const next = { ...template, ...patch };
    void onUpdate(template.id, next.name, next.muscle, next.sets, String(next.weight));
  }

  return (
    <article className="template-tile">
      <div className="template-tile-head">
        <input
          className="template-name"
          defaultValue={template.name}
          key={`${template.id}-name-${template.name}`}
          aria-label={`Название ${template.name}`}
          maxLength={80}
          onBlur={(event) => {
            if (event.target.value !== template.name) save({ name: event.target.value });
          }}
        />
        {confirmDelete ? (
          <button type="button" className="quiet danger tiny" onClick={() => void onDelete(template.id)}>
            Удалить
          </button>
        ) : (
          <button type="button" className="quiet danger tiny" aria-label={`Удалить шаблон ${template.name}`} onClick={() => setConfirmDelete(true)}>
            ×
          </button>
        )}
      </div>
      <select aria-label={`Группа мышц ${template.name}`} value={template.muscle} onChange={(event) => save({ muscle: event.target.value })}>
        {options.map((entry) => (
          <option key={entry.muscle} value={entry.muscle}>
            {entry.muscle}
          </option>
        ))}
      </select>
      <div className="template-tile-stats">
        <input
          className="sets"
          type="number"
          min={1}
          max={99}
          aria-label={`Подходы ${template.name}`}
          defaultValue={template.sets}
          key={`${template.id}-sets-${template.sets}`}
          onBlur={(event) => {
            const sets = Number(event.target.value);
            if (Number.isInteger(sets) && sets !== template.sets) save({ sets });
          }}
        />
        <input
          className="weight"
          aria-label={`Вес ${template.name}`}
          defaultValue={formatWeight(template.weight)}
          key={`${template.id}-weight-${template.weight}`}
          onBlur={(event) => {
            const weight = Number(event.target.value.trim().replace(",", "."));
            if (Number.isFinite(weight) && weight !== template.weight) save({ weight });
          }}
        />
        <span>кг</span>
      </div>
      <p className="template-progress">
        было {formatWeight(template.startWeight)} · {formatDelta(delta)}
      </p>
      <div className="template-tile-add">
        <select aria-label={`День для ${template.name}`} value={day} onChange={(event) => setDay(Number(event.target.value))}>
          {DAYS.map((entry) => (
            <option key={entry.id} value={entry.id}>
              {entry.label}
            </option>
          ))}
        </select>
        <button type="button" aria-label={`Добавить ${template.name} в день`} onClick={() => void onSchedule(template.id, day)}>
          +
        </button>
      </div>
    </article>
  );
}

function PastWeekCard({ week }: { week: PastWeek }) {
  const missed = week.exercises.filter((exercise) => !exercise.done).length;
  const done = week.exercises.length - missed;
  return (
    <details className="past-week">
      <summary>
        <span>{formatWeekRange(weekFromStart(week.startsOn))}</span>
        <span>
          {done}/{week.exercises.length}
          {missed > 0 ? <b className="missed-count"> · {missedLabel(missed)}</b> : null}
          {" · "}ходьба {week.walkedDays ?? 0}/7
          {(week.overateDays ?? 0) > 0 ? <b className="missed-count"> · переедания {week.overateDays}</b> : " · переедания 0"}
        </span>
      </summary>
      <ul className="past-list">
        {week.exercises.map((exercise) => (
          <li key={exercise.id} className={exercise.done ? undefined : "missed"}>
            <span>{DAYS.find((entry) => entry.id === exercise.day)?.label}</span>
            <span>{exercise.name}</span>
            <span>
              {exercise.sets} × {formatWeight(exercise.weight)} кг
            </span>
          </li>
        ))}
      </ul>
    </details>
  );
}

function HabitRow({
  label,
  checked,
  tone,
  onChange,
}: {
  label: string;
  checked: boolean;
  tone: "walked" | "overate";
  onChange: (done: boolean) => void;
}) {
  return (
    <label className={checked ? `habit ${tone} checked` : "habit"}>
      <input type="checkbox" checked={checked} aria-label={label} onChange={(event) => onChange(event.target.checked)} />
      <span>{label}</span>
    </label>
  );
}

function dayUnderPointer(x: number, y: number): number | null {
  const under = document.elementFromPoint(x, y);
  const value = under?.closest<HTMLElement>("[data-day]")?.dataset.day;
  if (value == null) return null;
  const day = Number(value);
  return Number.isInteger(day) ? day : null;
}

function ExerciseCard({
  exercise,
  missed,
  onDone,
  onDelete,
  onHover,
  onDropDay,
}: {
  exercise: Exercise;
  missed: boolean;
  onDone: Props["onDone"];
  onDelete: Props["onDelete"];
  onHover: (day: number | null) => void;
  onDropDay: (day: number) => void;
}) {
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [ghost, setGhost] = useState<{ x: number; y: number; width: number; offsetX: number; offsetY: number } | null>(null);
  const dragRef = useRef<{ pointerId: number; x: number; y: number; active: boolean } | null>(null);
  const className = [exercise.done ? "exercise done" : missed ? "exercise missed" : "exercise", dragging ? "dragging" : ""]
    .filter(Boolean)
    .join(" ");

  function beginDrag(event: ReactPointerEvent<HTMLElement>) {
    if (event.button !== 0 || (event.target as HTMLElement).closest("input, button")) return;
    const pointerId = event.pointerId;
    const originX = event.clientX;
    const originY = event.clientY;
    const rect = event.currentTarget.getBoundingClientRect();
    const offsetX = originX - rect.left;
    const offsetY = originY - rect.top;
    const width = rect.width;
    dragRef.current = { pointerId, x: originX, y: originY, active: false };

    const placeGhost = (x: number, y: number) => setGhost({ x, y, width, offsetX, offsetY });
    const track = (move: PointerEvent) => {
      const current = dragRef.current;
      if (!current || current.pointerId !== move.pointerId) return;
      const moved = (move.clientX - current.x) ** 2 + (move.clientY - current.y) ** 2 > 16;
      if (!current.active && !moved) return;
      if (!current.active) {
        current.active = true;
        setDragging(true);
      }
      placeGhost(move.clientX, move.clientY);
      onHover(dayUnderPointer(move.clientX, move.clientY));
    };
    const finish = (end: PointerEvent) => {
      if (end.pointerId !== pointerId) return;
      window.removeEventListener("pointermove", track);
      window.removeEventListener("pointerup", finish);
      window.removeEventListener("pointercancel", finish);
      const active = dragRef.current?.active ?? false;
      dragRef.current = null;
      setDragging(false);
      setGhost(null);
      onHover(null);
      if (!active) return;
      const day = dayUnderPointer(end.clientX, end.clientY);
      if (day != null) onDropDay(day);
    };
    window.addEventListener("pointermove", track);
    window.addEventListener("pointerup", finish);
    window.addEventListener("pointercancel", finish);
  }

  const preview = ghost
    ? createPortal(
        <div
          className={exercise.done ? "exercise done exercise-ghost" : missed ? "exercise missed exercise-ghost" : "exercise exercise-ghost"}
          style={{ left: ghost.x - ghost.offsetX, top: ghost.y - ghost.offsetY, width: ghost.width }}
        >
          <strong>{exercise.name}</strong>
          <p className="exercise-meta">
            {exercise.muscle} · {exercise.sets} × {formatWeight(exercise.weight)} кг
          </p>
        </div>,
        document.body,
      )
    : null;

  return (
    <article className={className} onPointerDown={beginDrag}>
      <div className="exercise-title">
        <input
          type="checkbox"
          checked={exercise.done}
          aria-label={`Выполнено: ${exercise.name}`}
          onChange={(event) => void onDone(exercise.id, event.target.checked)}
        />
        <strong>{exercise.name}</strong>
        {confirmDelete ? (
          <button type="button" className="quiet danger tiny" onClick={() => void onDelete(exercise.id)}>
            Удалить
          </button>
        ) : (
          <button type="button" className="quiet danger tiny" aria-label={`Удалить ${exercise.name}`} onClick={() => setConfirmDelete(true)}>
            ×
          </button>
        )}
      </div>
      <p className="exercise-meta">
        {exercise.muscle} · {exercise.sets} × {formatWeight(exercise.weight)} кг
      </p>
      {preview}
    </article>
  );
}

const MONTHS_SHORT = ["янв", "фев", "мар", "апр", "мая", "июн", "июл", "авг", "сен", "окт", "ноя", "дек"];
const MONTHS_FULL = [
  "января",
  "февраля",
  "марта",
  "апреля",
  "мая",
  "июня",
  "июля",
  "августа",
  "сентября",
  "октября",
  "ноября",
  "декабря",
];

function weekFromStart(iso: string): Date[] {
  const [year, month, day] = iso.split("-").map(Number);
  return DAYS.map((entry) => new Date(year, month - 1, day + entry.id));
}

function currentWeek(now: Date): Date[] {
  const weekday = now.getDay();
  const mondayOffset = weekday === 0 ? -6 : 1 - weekday;
  const monday = new Date(now.getFullYear(), now.getMonth(), now.getDate() + mondayOffset);
  return DAYS.map((entry) => new Date(monday.getFullYear(), monday.getMonth(), monday.getDate() + entry.id));
}

function isSameDay(left: Date, right: Date): boolean {
  return left.getFullYear() === right.getFullYear() && left.getMonth() === right.getMonth() && left.getDate() === right.getDate();
}

function formatWeekRange(days: Date[]): string {
  const start = days[0];
  const end = days[6];
  if (start.getMonth() === end.getMonth() && start.getFullYear() === end.getFullYear()) {
    return `${start.getDate()}–${end.getDate()} ${MONTHS_FULL[start.getMonth()]}`;
  }
  const startLabel = `${start.getDate()} ${MONTHS_SHORT[start.getMonth()]}`;
  const endLabel = `${end.getDate()} ${MONTHS_SHORT[end.getMonth()]}`;
  if (start.getFullYear() === end.getFullYear()) return `${startLabel} – ${endLabel}`;
  return `${startLabel} ${start.getFullYear()} – ${endLabel} ${end.getFullYear()}`;
}

function formatWeight(value: number): string {
  const rounded = Math.round(value * 100) / 100;
  return String(rounded);
}

function missedLabel(count: number): string {
  const mod10 = count % 10;
  const mod100 = count % 100;
  if (mod10 === 1 && mod100 !== 11) return `${count} пропущена`;
  if (mod10 >= 2 && mod10 <= 4 && (mod100 < 12 || mod100 > 14)) return `${count} пропущены`;
  return `${count} пропущено`;
}

function formatDelta(delta: number): string {
  if (delta > 0) return `+${delta}`;
  return String(delta);
}
