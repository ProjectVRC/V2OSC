import { appState } from '#lib/state/app-state.svelte.js';
import type { Backend, Providers, Settings, Snapshot } from '#lib/types/index.js';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { tick } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';

let settings: Partial<Settings>;
let status: Partial<Snapshot['status']>;
let defaults: [string, string];
const take = () => structuredClone({ settings, status, defaults }) as unknown as Snapshot;
const show = async () => {
  appState.snapshot = take();
  await tick();
};
const providers = (stt = '', tts = '') =>
  ({ stt, tts, localWhisper: true, vrcxd: { origin: '', problem: '' } }) satisfies Providers;

const microphones = vi.fn();
const playSound = vi.fn();
const setSetting = vi.fn((key: string, value: unknown) => {
  settings = { ...settings, [key]: value };
  return Promise.resolve(true);
});
const box = <T extends HTMLElement = HTMLInputElement>(id: string) =>
  document.getElementById(id) as T | null;
const open = async () => {
  render(Page);
  await screen.findByText('Audio');
};

beforeEach(() => {
  settings = {
    wake: 'computer',
    mode: 'stay',
    mic: '',
    speaker: '',
    wait: 10,
    forever: false,
    stay_commands: true,
    volume: 50,
    whisper: false,
  };
  status = { whisper: '', sound: '' };
  defaults = ['Headset', 'Speakers'];
  microphones.mockReset().mockResolvedValue(['Headset', 'Webcam']);
  playSound.mockReset().mockResolvedValue(undefined);
  setSetting.mockClear();
  appState.snapshot = take();
  appState.providers = providers();
  appState.api = {
    setSetting,
    microphones,
    playSound,
    speakers: () => Promise.resolve(['Speakers']),
    state: () => Promise.resolve(take()),
  } as unknown as Backend;
});

describe('Audio', () => {
  it('follows the mode, default devices and Whisper problem', async () => {
    await open();
    const mic = box<HTMLSelectElement>('device-mic')!;
    expect(mic.selectedOptions[0].text).toBe('System default: Headset');
    expect(box('wait')).toBeInTheDocument();

    microphones.mockResolvedValue(['Webcam']);
    settings.mode = 'each';
    defaults = ['Webcam', 'Speakers'];
    status.whisper = 'Local Whisper model missing.';
    await show();
    expect(box('wait')).toBeNull();
    expect(mic.selectedOptions[0].text).toBe('System default: Webcam');
    expect(screen.getByText('Local Whisper model missing.')).toBeInTheDocument();
    await waitFor(() => expect([...mic.options].map((o) => o.value)).toEqual(['', 'Webcam']));
  });

  it("leaves a box you're typing in alone", async () => {
    await open();
    const wake = screen.getByDisplayValue('computer');
    await userEvent.clear(wake);
    await userEvent.type(wake, 'rob');
    settings.mode = 'each';
    defaults = ['Webcam', 'Speakers'];
    await show();
    expect(wake).toHaveValue('rob');
    expect(wake).toHaveFocus();
    expect(setSetting).not.toHaveBeenCalled();
    await userEvent.type(wake, 'ot');
    await userEvent.tab();
    expect(setSetting).toHaveBeenCalledExactlyOnceWith('wake', 'robot');
  });

  it('does not look for devices with every snapshot', async () => {
    await open();
    settings.volume = 60;
    await show();
    expect(microphones).toHaveBeenCalledOnce();
  });

  it('keeps a chosen device that is not connected in the list', async () => {
    settings.mic = 'Old mic';
    appState.snapshot = take();
    await open();
    const mic = box<HTMLSelectElement>('device-mic')!;
    expect(mic.selectedOptions[0].text).toBe('Old mic (not connected)');
    await userEvent.selectOptions(mic, 'Webcam');
    expect(setSetting).toHaveBeenCalledWith('mic', 'Webcam');
    await waitFor(() => expect(mic.options).toHaveLength(3));
    expect(mic).toHaveValue('Webcam');
  });

  it('keeps the seconds between 1 and 30', async () => {
    settings.wait = 30;
    appState.snapshot = take();
    await open();
    const wait = box('wait')!;
    await fireEvent.change(wait, { target: { value: '99' } });
    expect(setSetting).toHaveBeenLastCalledWith('wait', 30);
    await waitFor(() => expect(wait).toHaveValue(30));
    await fireEvent.change(wait, { target: { value: '-4' } });
    expect(setSetting).toHaveBeenLastCalledWith('wait', 1);
    await waitFor(() => expect(wait).toHaveValue(1));
    setSetting.mockClear();
    await fireEvent.change(wait, { target: { value: '' } });
    await waitFor(() => expect(wait).toHaveValue(1));
    expect(setSetting).not.toHaveBeenCalled();
  });

  it('has no use for the seconds without a time limit', async () => {
    await open();
    await userEvent.click(screen.getByLabelText('No time limit'));
    expect(setSetting).toHaveBeenCalledWith('forever', true);
    await waitFor(() => expect(box('wait')).toBeDisabled());
  });

  it('shows the volume while you drag, and plays it afterwards', async () => {
    await open();
    const volume = box('volume')!;
    await fireEvent.input(volume, { target: { value: '80' } });
    await show(); // a snapshot in the middle of the drag
    expect(screen.getByText('80%')).toBeInTheDocument();
    expect(volume).toHaveValue('80');
    expect(setSetting).not.toHaveBeenCalled();
    await fireEvent.change(volume);
    await waitFor(() => expect(playSound).toHaveBeenCalledWith('done'));
    expect(setSetting).toHaveBeenCalledWith('volume', 80);
    expect(screen.getByText('80%')).toBeInTheDocument();
  });

  it('goes back to what is saved when saving fails', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    await open();
    setSetting.mockRejectedValueOnce('The disk is full');
    const volume = box('volume')!;
    await fireEvent.input(volume, { target: { value: '80' } });
    await fireEvent.change(volume);
    await waitFor(() => expect(volume).toHaveValue('50'));
    expect(playSound).not.toHaveBeenCalled();

    setSetting.mockRejectedValueOnce('The disk is full');
    const forever = screen.getByLabelText('No time limit');
    await userEvent.click(forever);
    await waitFor(() => expect(forever).not.toBeChecked());
    error.mockRestore();
  });

  it('still opens when the devices cannot be listed', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    microphones.mockRejectedValue('no');
    await open();
    expect(box<HTMLSelectElement>('device-mic')!.options).toHaveLength(1);
    error.mockRestore();
  });

  it('switches and plays each sound', async () => {
    await open();
    const sound = screen.getByRole('switch', { name: 'Command done' });
    await userEvent.click(sound);
    expect(setSetting).toHaveBeenCalledWith('sound_done', true);
    await waitFor(() => expect(sound).toHaveAttribute('aria-checked', 'true'));
    await userEvent.click(screen.getAllByTitle('Hear it')[1]);
    expect(playSound).toHaveBeenCalledWith('asleep');
  });

  it('offers the speech services only when they are set up', async () => {
    await open();
    expect(screen.getByText(/^\s*Record uses local Vosk\./)).toBeInTheDocument();
    expect(box('remote')).toBeNull();
    expect(box('feedback')).toBeNull();
    appState.providers = providers('https://stt.test', 'https://tts.test');
    await tick();
    expect(screen.getByText(/^\s*Record uses https:\/\/stt\.test\./)).toBeInTheDocument();
    expect(box('remote')).toBeInTheDocument();
    expect(box('feedback')).toBeInTheDocument();
    expect(box('retryRemote')).toBeNull();
    settings.whisper = true;
    await show();
    expect(box('retryRemote')).toBeInTheDocument();
  });
});
