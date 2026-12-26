import { mount } from 'svelte';
import './app.css';
import App from './App.svelte';
import { language } from './lib/text';

document.documentElement.lang = language;
mount(App, { target: document.getElementById('app')! });
