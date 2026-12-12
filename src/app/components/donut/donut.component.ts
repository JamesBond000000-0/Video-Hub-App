import { Component, input, ChangeDetectionStrategy } from '@angular/core';

@Component({
  standalone: false,
  selector: 'app-donut',
  templateUrl: './donut.component.html',
  changeDetection: ChangeDetectionStrategy.Eager,
  styleUrls: ['./donut.component.scss']
})
export class DonutComponent {

  readonly darkMode = input<boolean>();
  readonly percent = input<number>();
  readonly timeRemaining = input<number>();

  constructor() { }

}
