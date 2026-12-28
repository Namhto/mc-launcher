import { useEffect, useState } from "react";
import { type AppInfo, commands, type Page } from "../core/bindings";
import { OutLink } from "../parts/OutLink";
import { Group, Row } from "../parts/Rows";
import { dayFormat } from "../text/day";
import { say } from "../text/say";

/** Of a day such as "2026-12-20", whatever the time is where the player lives. */
const dayOf = (released: string) => dayFormat("UTC").format(new Date(released));

/** What MC Launcher is, and where the player learns more of it. */
export function About() {
  const [info, setInfo] = useState<AppInfo>();
  const [problem, setProblem] = useState<{ page: Page; message: string }>();
  useEffect(() => {
    void commands.appInfo().then(setInfo);
  }, []);

  const open = async (page: Page) => {
    setProblem(undefined);
    const answer = await commands.openPage(page);
    if (answer.status === "error") setProblem({ page, message: answer.error.message });
  };
  const problemOf = (page: Page) => (problem?.page === page ? problem.message : "");

  return (
    <Group title={say("about.title")}>
      <Row name={say("about.version")}>
        <span className="about-version">{info?.version}</span>
      </Row>
      <Row name={say("about.released")}>
        {info && <span>{info.released ? dayOf(info.released) : say("about.not-released")}</span>}
      </Row>
      <Row name={say("about.website")} problem={problemOf("website")}>
        <OutLink onClick={() => void open("website")}>{say("about.website.address")}</OutLink>
      </Row>
      <Row name={say("about.issues")} problem={problemOf("issues")}>
        <OutLink onClick={() => void open("issues")}>{say("about.issues.link")}</OutLink>
      </Row>
      <Row name={say("about.privacy")} line={say("about.privacy.line")} problem={problemOf("privacy")}>
        <OutLink label={say("about.privacy.which")} onClick={() => void open("privacy")}>
          {say("about.privacy.link")}
        </OutLink>
      </Row>
    </Group>
  );
}
