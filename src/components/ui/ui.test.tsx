import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Button } from "./button";
import { Switch } from "./switch";
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from "./tooltip";

describe("shadcn ui foundation", () => {
  it("button_renders_with_variant", () => {
    render(<Button variant="outline">Go</Button>);
    const btn = screen.getByRole("button", { name: "Go" });
    expect(btn).toHaveAttribute("data-slot", "button");
    expect(btn).toHaveAttribute("data-variant", "outline");
  });

  it("tooltip_shows_content_on_hover", async () => {
    render(
      <TooltipProvider delayDuration={0}>
        <Tooltip>
          <TooltipTrigger>Hover me</TooltipTrigger>
          <TooltipContent>Helpful label</TooltipContent>
        </Tooltip>
      </TooltipProvider>,
    );
    await userEvent.hover(screen.getByText("Hover me"));
    expect(await screen.findByRole("tooltip")).toHaveTextContent("Helpful label");
  });

  it("switch_toggles", async () => {
    render(<Switch aria-label="X" />);
    await userEvent.click(screen.getByRole("switch", { name: "X" }));
    expect(screen.getByRole("switch", { name: "X" })).toHaveAttribute("aria-checked", "true");
  });
});
