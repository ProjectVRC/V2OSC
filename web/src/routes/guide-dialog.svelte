<script lang="ts">
  import Modal from '#lib/components/Modal.svelte';
  import { onMount } from 'svelte';
  import AudioSettings from './guide/audio-settings.svelte';
  import AutomaticPresets from './guide/automatic-presets.svelte';
  import CameraAndSize from './guide/camera-and-size.svelte';
  import ChangingAvatars from './guide/changing-avatars.svelte';
  import ChatboxMessages from './guide/chatbox-messages.svelte';
  import Contact from './guide/contact.svelte';
  import EditingToggles from './guide/editing-toggles.svelte';
  import GettingStarted from './guide/getting-started.svelte';
  import Presets from './guide/presets.svelte';
  import Troubleshooting from './guide/troubleshooting.svelte';
  import WhatsNew from './guide/whats-new.svelte';
  import WhatToSay from './guide/what-to-say.svelte';

  interface Props {
    wake: string;
    /** Opens there instead of at the beginning. */
    section?: 'new';
    onclose: () => void;
  }

  let { wake, section, onclose }: Props = $props();

  const TITLES = {
    start: 'Getting started',
    say: 'What to say',
    avatars: 'Changing avatars',
    presets: 'Presets',
    edit: 'Editing toggles',
    game: 'Camera, size and more',
    chat: 'Chatbox messages',
    auto: 'Automatic presets',
    voice: 'Audio settings',
    help: "If something's wrong",
    new: "What's new",
    contact: 'Contact',
  };

  let article: HTMLElement;

  const show = (id: string, options?: ScrollIntoViewOptions) =>
    article.querySelector(`#g-${id}`)?.scrollIntoView(options);

  onMount(() => {
    if (section) show(section);
  });

  // The dimmed area around the guide counts as the dialog itself.
  function clickOutside({ target }: MouseEvent) {
    if (target instanceof HTMLDialogElement && target.id === 'guide') target.close();
  }
</script>

<svelte:window onclick={clickOutside} />

<Modal id="guide" {onclose}>
  {#snippet children(close)}
    <header>
      <b>How to use V2OSC</b>
      <button type="button" class="close" title="Close (Esc)" onclick={close}>✕</button>
    </header>
    <nav>
      {#each Object.entries(TITLES) as [id, title] (id)}
        <button type="button" onclick={() => show(id, { behavior: 'smooth' })}>{title}</button>
      {/each}
    </nav>
    <article bind:this={article}>
      <section id="g-start">
        <h2>{TITLES.start}</h2>
        <GettingStarted />
      </section>
      <section id="g-say">
        <h2>{TITLES.say}</h2>
        <WhatToSay {wake} />
      </section>
      <section id="g-avatars">
        <h2>{TITLES.avatars}</h2>
        <ChangingAvatars {wake} />
      </section>
      <section id="g-presets">
        <h2>{TITLES.presets}</h2>
        <Presets />
      </section>
      <section id="g-edit">
        <h2>{TITLES.edit}</h2>
        <EditingToggles />
      </section>
      <section id="g-game">
        <h2>{TITLES.game}</h2>
        <CameraAndSize {wake} />
      </section>
      <section id="g-chat">
        <h2>{TITLES.chat}</h2>
        <ChatboxMessages {wake} />
      </section>
      <section id="g-auto">
        <h2>{TITLES.auto}</h2>
        <AutomaticPresets />
      </section>
      <section id="g-voice">
        <h2>{TITLES.voice}</h2>
        <AudioSettings {wake} />
      </section>
      <section id="g-help">
        <h2>{TITLES.help}</h2>
        <Troubleshooting />
      </section>
      <section id="g-new">
        <h2>{TITLES.new}</h2>
        <WhatsNew />
      </section>
      <section id="g-contact">
        <h2>{TITLES.contact}</h2>
        <Contact />
      </section>
    </article>
  {/snippet}
</Modal>
