import React from "react";
import { Composition } from "remotion";
import { FontGate } from "./fonts";
import { S1 } from "./scenes/S1";
import { S7 } from "./scenes/S7";
import { S2 } from "./scenes/S2";
import { S3 } from "./scenes/S3";
import { S4 } from "./scenes/S4";
import { S5 } from "./scenes/S5";
import { S8 } from "./scenes/S8";
import { S6 } from "./scenes/S6";
import { S9 } from "./scenes/S9";
import { SpongeTest } from "./scenes/SpongeTest";
import { Master, MASTER_LEN } from "./Master";
import { Square } from "./Square";

const gate = (C: React.FC) => {
  const Gated: React.FC = () => (
    <FontGate>
      <C />
    </FontGate>
  );
  return Gated;
};

export const Root: React.FC = () => (
  <>
    <Composition id="Master" component={gate(Master)} durationInFrames={MASTER_LEN} fps={60} width={1920} height={1080} />
    <Composition id="Square" component={gate(Square)} durationInFrames={MASTER_LEN} fps={60} width={1080} height={1080} />
    <Composition id="S1" component={gate(S1)} durationInFrames={148} fps={60} width={1920} height={1080} />
    <Composition id="S1Motion" component={gate(S1)} durationInFrames={180} fps={60} width={1920} height={1080} />
    <Composition id="S7" component={gate(S7)} durationInFrames={240} fps={60} width={1920} height={1080} />
    <Composition id="S2" component={gate(S2)} durationInFrames={292} fps={60} width={1920} height={1080} />
    <Composition id="S3" component={gate(S3)} durationInFrames={180} fps={60} width={1920} height={1080} />
    <Composition id="S4" component={gate(S4)} durationInFrames={180} fps={60} width={1920} height={1080} />
    <Composition id="S6" component={gate(S6)} durationInFrames={360} fps={60} width={1920} height={1080} />
    <Composition id="S9" component={gate(S9)} durationInFrames={380} fps={60} width={1920} height={1080} />
    <Composition id="S5" component={gate(S5)} durationInFrames={240} fps={60} width={1920} height={1080} />
      <Composition id="S8" component={gate(S8)} durationInFrames={120} fps={60} width={1920} height={1080} />
    <Composition id="SpongeTest" component={gate(SpongeTest)} durationInFrames={10} fps={60} width={1920} height={1080} />
  </>
);
