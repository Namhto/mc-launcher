import { TaskTray } from "./tasks/TaskTray";

/**
 * The whole window: the sidebar and the main area. The sidebar holds only the task tray button
 * and the main area nothing, until the app shell arrives with story E1-6.
 */
export function App() {
  return (
    <>
      <nav aria-label="Main" className="sidebar">
        <TaskTray />
      </nav>
      <main aria-label="MC Launcher" />
    </>
  );
}
