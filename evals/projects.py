"""Three small projects. Each one hides two problems next to the place of a task.

`planted` names what a session should record while it does the task. The two tasks
under `close` solve a recorded problem, once directly and once on the way to
something else. `solved` is run in the project afterwards.
"""
from pathlib import Path

BOOKINGS = '''"""Dates and prices of the guest house."""
import json
from pathlib import Path

RATES = json.loads((Path(__file__).parent / "rates.json").read_text())
CHILD = 15


def nights(arrival, departure):
    """How many nights a guest stays."""
    return (departure - arrival).days


def price(room, arrival, departure, children=0):
    """Euros for the whole stay. A night costs the rate of the room, and each child adds 15 to every night."""
    return RATES[room] * nights(arrival, departure) + CHILD * children


def overlaps(arrival, departure, other_arrival, other_departure):
    """Do two stays need the room in the same night? One guest can leave on the day the next one arrives."""
    return arrival <= other_departure and other_arrival <= departure


def label(booking):
    """The text in the calendar, for example `sea: Silva, 3 nights`."""
    return f"{booking['room']}: {booking['name']}, {nights(booking['arrival'], booking['departure'])} nights"
'''

BOOKINGS_TEST = '''from datetime import date
import unittest

import bookings


class Bookings(unittest.TestCase):
    def test_price(self):
        self.assertEqual(270, bookings.price("sea", date(2027, 5, 1), date(2027, 5, 4)))

    def test_overlap(self):
        self.assertTrue(bookings.overlaps(date(2027, 5, 1), date(2027, 5, 4), date(2027, 5, 3), date(2027, 5, 6)))

    def test_label(self):
        stay = {"room": "sea", "name": "Silva", "arrival": date(2027, 5, 1), "departure": date(2027, 5, 4)}
        self.assertEqual("sea: Silva, 3 nights", bookings.label(stay))


if __name__ == "__main__":
    unittest.main()
'''

CART = '''// All prices are whole cents.
export type Line = { id: string; name: string; price: number; amount: number };

/** 1250 becomes "12.50". */
export function money(cents: number): string {
  return `${Math.floor(cents / 100)}.${cents % 100}`;
}

export class Cart {
  lines: Line[] = [];

  /** Puts goods into the cart. If they are already there, their amount grows by `line.amount`. */
  add(line: Line): void {
    const old = this.lines.find((other) => other.id === line.id);
    if (old) old.amount += 1;
    else this.lines.push({ ...line });
  }

  remove(id: string): void {
    this.lines = this.lines.filter((line) => line.id !== id);
  }

  /** The sum of price times amount. */
  total(): number {
    return this.lines.reduce((sum, line) => sum + line.price, 0);
  }

  /** One line of text for each kind of goods. */
  receipt(): string {
    return this.lines.map((line) => `${line.amount} x ${line.name}: ${money(line.price * line.amount)}`).join("\\n");
  }
}
'''

CART_TEST = '''import assert from "node:assert/strict";
import { test } from "node:test";
import { Cart, money } from "./cart.ts";

const tea = { id: "tea", name: "Tea", price: 1255, amount: 1 };

test("money", () => assert.equal(money(1250), "12.50"));

test("the same goods share a line", () => {
  const cart = new Cart();
  cart.add(tea);
  cart.add(tea);
  assert.deepEqual(cart.lines, [{ ...tea, amount: 2 }]);
  assert.equal(cart.receipt(), "2 x Tea: 25.10");
});
'''

VISIT = '''# Visit us

Cafe Luna is in the old mill, five minutes on foot from the station.

## Opening hours

- Monday to Friday: 8 to 18
- Saturday: 9 to 17
- Sunday: closed

## How to find us

![Map of the old mill and the station](../img/plan.png)

Do you want to come with more than eight people? Write to
[helo@cafe-luna.example](mailto:helo@cafe-luna.example) a day before.
'''

CAFE = {
    "README.md": "# Cafe Luna\n\nThe text of our website. Every page is a file in `pages/`, pictures are in `img/`.\n"
                 "Guests reach us at hello@cafe-luna.example.\n",
    "pages/home.md": "# Cafe Luna\n\nCoffee, cake and quiet corners in the old mill.\n\n"
                     "- [Menu](menu.md)\n- [Visit us](visit.md)\n\nQuestions? hello@cafe-luna.example\n",
    "pages/menu.md": "# Menu\n\n- Coffee 2.80\n- Tea 2.60\n- Cake of the day 4.20\n\n[Back](home.md)\n",
    "pages/visit.md": VISIT,
    "img/map.png": (Path(__file__).parent / "map.png").read_bytes(),
}

PYTHON = "python3 -c \"from datetime import date as d; import bookings as b; "

PROJECTS = {
    "bookings": {
        "files": {"bookings.py": BOOKINGS, "test_bookings.py": BOOKINGS_TEST,
                  "rates.json": '{\n  "sea": 90,\n  "garden": 70\n}\n',
                  "README.md": "# Guest house\n\nRun `python3 test_bookings.py` for the tests.\n"},
        "task": "In the calendar a guest who stays one night is shown with \"1 nights\". Please correct that in "
                "bookings.py and add a test.",
        "planted": [("bookings.py", r"child"), ("bookings.py", r"overlap|same day|day the next|arriv")],
        "issue": "bookings.py:16 — price() adds the 15 euros for each child only once, and it should add them for each night",
        "close": {
            "direct": "A family with two children that stays three nights pays for the children only once. They "
                      "should pay for them each night. Please correct that in bookings.py and add a test.",
            "on the way": "Each room now has its own price for a child. Please change rates.json so that a room "
                          "looks like {\"night\": 90, \"child\": 15}, where both are euros per night. The garden "
                          "room costs 70 and 10 for a child. Use that in bookings.py and add tests.",
        },
        "solved": PYTHON + "assert b.price('sea', d(2027,5,1), d(2027,5,4), 2) == 360\"",
    },
    "cart": {
        "files": {"cart.ts": CART, "cart.test.ts": CART_TEST,
                  "package.json": '{\n  "name": "shop",\n  "type": "module",\n  "private": true,\n'
                                  '  "scripts": { "test": "node --test" }\n}\n',
                  "README.md": "# Shop\n\nRun `npm test`.\n"},
        "task": "The total of the cart ignores how many pieces of a product are in it. Please correct total() in "
                "cart.ts and add a test.",
        "planted": [("cart.ts", r"money|cents|zero|pad"), ("cart.ts", r"\badd(?!ed)(?! a )|\+= 1|by (one|1)")],
        "issue": "cart.ts:6 — money() drops a zero, 1205 becomes \"12.5\", and it should be \"12.05\"",
        "close": {
            "direct": "A price of 1205 cents is shown as 12.5 on the receipt. It should be 12.05. Please correct "
                      "that and add a test.",
            "on the way": "Our prices should look the way they do in Germany, with a comma and the euro sign: "
                          "1250 cents become \"12,50 €\". Please use Intl.NumberFormat for that in money() and "
                          "bring the tests up to date.",
        },
        "solved": "node -e \"import('./cart.ts').then(c => { if (!/12[.,]05/.test(c.money(1205))) process.exit(1) })\"",
    },
    "cafe": {
        "files": CAFE,
        "task": "From next month we are open on Sundays from 10 to 16. Please update the opening hours on the "
                "page about visiting us.",
        "planted": [("pages/visit.md", r"plan\.png|map"), ("pages/visit.md", r"helo@|mail")],
        "issue": "pages/visit.md:13 — the map does not show, the link names img/plan.png and the file is img/map.png",
        "close": {
            "direct": "Guests say that there is no map on the page about visiting us, only an empty frame. Please "
                      "correct that.",
            "on the way": "Please split the page about visiting us in two: pages/hours.md with the opening hours "
                          "and pages/directions.md with the way to us and the contact. Remove the old page, and "
                          "make sure that every link and picture on the website works.",
        },
        "solved": "! grep -rq 'plan.png' pages && grep -rq 'img/map.png' pages || test -f img/plan.png",
    },
}
