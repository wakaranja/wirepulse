import { Form } from '@inertiajs/react';

import AuthShell, { Field } from '../../components/AuthShell';
import { Button } from '../../components/ui';

export default function Setup() {
    return (
        <AuthShell
            title="Welcome to WirePulse"
            subtitle="Create the account that can open this dashboard. You only do this once."
        >
            <Form action="/setup" method="post" resetOnError={['password', 'password_confirmation']}>
                {({ errors, processing }) => (
                    <>
                        <Field label="Name" name="name" autoComplete="name" error={errors.name} />
                        <Field label="Email" name="email" type="email" autoComplete="username" error={errors.email} />
                        <Field
                            label="Password"
                            name="password"
                            type="password"
                            autoComplete="new-password"
                            error={errors.password}
                        />
                        <Field
                            label="Confirm password"
                            name="password_confirmation"
                            type="password"
                            autoComplete="new-password"
                        />
                        <Button
                            type="submit"
                            variant="primary"
                            disabled={processing}
                            className="mt-2 w-full justify-center py-2"
                        >
                            Create account
                        </Button>
                    </>
                )}
            </Form>
        </AuthShell>
    );
}
